//! Kayıpsız kesme: MP4/MOV içindeki kareleri ve sesi olduğu gibi kopyalar, yalnız dizini yeniden yazar.
use crate::depo::Pay;
use std::{
    fs::File,
    io::{BufWriter, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::atomic::Ordering::Relaxed,
};

#[derive(Clone, Copy, Debug)]
pub struct Ornek {
    yer: u64,
    boy: u32,
    dts: i64,
    pts: i64,
    sure: u32,
}
#[derive(Debug, Default)]
pub struct Iz {
    olcek: u32,
    stsd: Vec<u8>,
    imza: Vec<u8>,
    matris: Vec<u8>,
    en_boy: [u8; 8],
    dil: u16,
    ornek: Vec<Ornek>,
    /// Anahtar kareler: gösterim anı ve sıra.
    anahtar: Vec<(i64, usize)>,
    /// Kareyi yarım bırakmadan kesilebilen yerler: gösterim anı ve sıra.
    kapali: Vec<(i64, usize)>,
}
#[derive(Debug, Default)]
pub struct Mp4 {
    pub yol: PathBuf,
    ftyp: Vec<u8>,
    tarih: u32,
    pub goruntu: Option<Iz>,
    pub ses: Option<Iz>,
}

fn u32a(v: &[u8], i: usize) -> Option<u32> {
    Some(u32::from_be_bytes(v.get(i..i + 4)?.try_into().ok()?))
}
fn u64a(v: &[u8], i: usize) -> Option<u64> {
    Some(u64::from_be_bytes(v.get(i..i + 8)?.try_into().ok()?))
}
/// Bir kutunun içindeki kutular.
fn kutular(v: &[u8]) -> Vec<([u8; 4], &[u8])> {
    let (mut l, mut i) = (vec![], 0usize);
    while let (Some(n), Some(ad)) = (u32a(v, i), v.get(i + 4..i + 8)) {
        let (bas, n) = match n {
            0 => (8, v.len() - i),
            1 => (16, u64a(v, i + 8).unwrap_or(0) as usize),
            n => (8, n as usize),
        };
        let Some(ic) = i.checked_add(n).filter(|_| n >= bas).and_then(|s| v.get(i + bas..s)) else { break };
        l.push((ad.try_into().unwrap(), ic));
        i += n;
    }
    l
}
fn bul<'a>(v: &'a [u8], yol: &[&[u8; 4]]) -> Option<&'a [u8]> {
    yol.iter().try_fold(v, |v, ad| kutular(v).into_iter().find(|k| k.0 == **ad).map(|k| k.1))
}

impl Iz {
    pub fn son(&self) -> f64 {
        self.ornek.iter().map(|o| o.pts + o.sure as i64).max().unwrap_or(0) as f64 / self.olcek as f64
    }
    /// İlk örneğin filmdeki anı; ısınma sesi eksi çıkar.
    pub fn ilk(&self) -> f64 {
        self.sn(self.ornek.iter().take(64).map(|o| o.pts).min().unwrap_or(0))
    }
    /// Görüntünün boyu; sesin boyu sıfırdır.
    pub fn olcu(&self) -> [u32; 2] {
        [0, 4].map(|i| u32a(&self.en_boy, i).unwrap_or(0) >> 16)
    }
    pub fn fps(&self) -> f64 {
        self.ornek.len() as f64 / (self.son() - self.ilk()).max(0.001)
    }
    fn sn(&self, t: i64) -> f64 {
        t as f64 / self.olcek as f64
    }
    /// `t`den önceki ve sonraki anahtar kare.
    pub fn komsu(&self, t: f64) -> [f64; 2] {
        let x = (t * self.olcek as f64).round() as i64;
        let i = self.anahtar.partition_point(|a| a.0 <= x);
        [i.checked_sub(1).map_or(0.0, |i| self.sn(self.anahtar[i].0)), self.anahtar.get(i).map_or(f64::MAX, |a| self.sn(a.0))]
    }
    /// `t`den sonraki ilk bitirilebilir yer.
    fn bitis(&self, t: f64) -> (i64, usize) {
        let x = ((t - 0.001) * self.olcek as f64).round() as i64;
        let i = self.kapali.partition_point(|a| a.0 < x);
        self.kapali.get(i).or(self.kapali.last()).copied().unwrap_or((0, 0))
    }
    pub fn son_otur(&self, t: f64) -> f64 {
        self.sn(self.bitis(t).0)
    }
    fn dizinle(&mut self) {
        let n = self.ornek.len();
        let mut az = vec![i64::MAX; n + 1];
        for i in (0..n).rev() {
            az[i] = az[i + 1].min(self.ornek[i].pts);
        }
        let mut cok = i64::MIN;
        for i in 0..n {
            cok = cok.max(self.ornek[i].pts);
            if i + 1 < n {
                if cok < az[i + 1] {
                    self.kapali.push((az[i + 1], i + 1));
                }
            } else {
                self.kapali.push((self.ornek.iter().rev().take(64).map(|o| o.pts + o.sure as i64).max().unwrap_or(0), n));
            }
        }
        self.anahtar.sort_unstable();
    }
}

impl Mp4 {
    /// Yapısı kayıpsız kesmeye uymayan dosyada `None`.
    pub fn oku(yol: &Path) -> Option<Self> {
        let mut f = File::open(yol).ok()?;
        let boy = f.metadata().ok()?.len();
        let (mut i, mut ftyp, mut moov) = (0u64, vec![], vec![]);
        while i + 8 <= boy {
            f.seek(SeekFrom::Start(i)).ok()?;
            let mut b = [0u8; 16];
            let k = f.read(&mut b).ok()?;
            let (bas, n) = match u32a(&b, 0)? {
                0 => (8, boy - i),
                1 if k == 16 => (16, u64a(&b, 8)?),
                n => (8, n as u64),
            };
            if n < bas || i + n > boy && &b[4..8] != b"mdat" {
                break;
            }
            let hedef = match &b[4..8] {
                b"ftyp" => Some(&mut ftyp),
                b"moov" => Some(&mut moov),
                _ => None,
            };
            if let Some(h) = hedef {
                if n > 256 << 20 {
                    return None;
                }
                f.seek(SeekFrom::Start(i + bas)).ok()?;
                (&mut f).take(n - bas).read_to_end(h).ok()?;
            }
            i = i.checked_add(n)?;
        }
        let mvhd = bul(&moov, &[b"mvhd"])?;
        let film_olcek = u32a(mvhd, if mvhd[0] == 1 { 20 } else { 12 })? as f64;
        if bul(&moov, &[b"mvex"]).is_some() {
            return None;
        }
        let mut m = Mp4 { yol: yol.into(), ftyp, tarih: if mvhd[0] == 0 { u32a(mvhd, 4)? } else { 0 }, ..Default::default() };
        for (_, t) in kutular(&moov).into_iter().filter(|k| &k.0 == b"trak") {
            let Some(tur) = bul(t, &[b"mdia", b"hdlr"]).and_then(|h| h.get(8..12)) else { continue };
            let yer = match tur {
                b"vide" => &mut m.goruntu,
                b"soun" => &mut m.ses,
                _ => continue,
            };
            // Kapalı ses izleri ve kapak resmi atlanır.
            let ornek_var = bul(t, &[b"mdia", b"minf", b"stbl", b"stsz"]).and_then(|z| u32a(z, 8)).is_some_and(|n| n > 0);
            if yer.is_some() || !ornek_var {
                continue;
            }
            *yer = Some(iz(t, film_olcek, boy)?);
        }
        m.goruntu.as_ref().filter(|g| !g.anahtar.is_empty())?;
        Some(m)
    }
    /// Aynı ayarla çekilmiş dosyalar kayıpsız birleşir.
    pub fn uyar(&self, d: &Mp4) -> bool {
        let g = |m: &Mp4| m.goruntu.as_ref().map(|g| (g.imza.clone(), g.matris.clone()));
        let s = match (&self.ses, &d.ses) {
            (Some(a), Some(b)) => a.imza == b.imza && a.olcek == b.olcek,
            _ => true,
        };
        g(self) == g(d) && s
    }
    /// Ses tek başına m4a olarak çıkarılabilir mi?
    pub fn m4a_olur(&self) -> bool {
        self.ses.as_ref().is_some_and(|s| [&b"mp4a"[..], b"alac"].contains(&&s.imza[..4]))
    }
}
fn iz(t: &[u8], film_olcek: f64, boy: u64) -> Option<Iz> {
    let tkhd = bul(t, &[b"tkhd"])?;
    let k = if tkhd[0] == 1 { 52 } else { 40 };
    let mdhd = bul(t, &[b"mdia", b"mdhd"])?;
    let (olcek, dil) = if mdhd[0] == 1 { (u32a(mdhd, 20)?, u32a(mdhd, 32)?) } else { (u32a(mdhd, 12)?, u32a(mdhd, 20)?) };
    if olcek == 0 {
        return None;
    }
    let stbl = bul(t, &[b"mdia", b"minf", b"stbl"])?;
    let al = |ad: &[u8; 4]| bul(stbl, &[ad]);
    let stsd = al(b"stsd")?;
    let mut o = Iz { olcek, dil: (dil >> 16) as u16, matris: tkhd.get(k..k + 36)?.to_vec(), en_boy: tkhd.get(k + 36..k + 44)?.try_into().ok()?, imza: imza(stsd)?, ..Default::default() };
    if u32a(stsd, 4)? != 1 {
        return None;
    }
    o.stsd = kutu(b"stsd", stsd);
    // Boylar
    let z = al(b"stsz")?;
    let (sabit, n) = (u32a(z, 4)?, u32a(z, 8)? as usize);
    if n > 20_000_000 || sabit == 0 && z.len() < 12 + n * 4 {
        return None;
    }
    let mut l = vec![Ornek { yer: 0, boy: sabit, dts: 0, pts: 0, sure: 0 }; n];
    if sabit == 0 {
        for (i, x) in l.iter_mut().enumerate() {
            x.boy = u32a(z, 12 + i * 4)?;
        }
    }
    // Süreler
    let s = al(b"stts")?;
    let (mut i, mut dts) = (0, 0i64);
    for j in 0..u32a(s, 4)? as usize {
        let (kac, d) = (u32a(s, 8 + j * 8)? as usize, u32a(s, 12 + j * 8)?);
        for x in l.iter_mut().skip(i).take(kac) {
            (x.dts, x.pts, x.sure) = (dts, dts, d);
            dts += d as i64;
        }
        i = i.saturating_add(kac);
    }
    if i < n {
        return None;
    }
    if let Some(c) = al(b"ctts") {
        let mut i = 0;
        for j in 0..u32a(c, 4)? as usize {
            let (kac, d) = (u32a(c, 8 + j * 8)? as usize, u32a(c, 12 + j * 8)? as i32);
            for x in l.iter_mut().skip(i).take(kac) {
                x.pts += d as i64;
            }
            i = i.saturating_add(kac);
        }
    }
    // Dosyadaki yerler
    let yerler: Vec<u64> = match (al(b"stco"), al(b"co64")) {
        (Some(c), _) => c.get(8..)?.chunks_exact(4).take(u32a(c, 4)? as usize).map(|x| u32a(x, 0).unwrap() as u64).collect(),
        (_, Some(c)) => c.get(8..)?.chunks_exact(8).take(u32a(c, 4)? as usize).map(|x| u64a(x, 0).unwrap()).collect(),
        _ => return None,
    };
    let c = al(b"stsc")?;
    let say = u32a(c, 4)? as usize;
    let mut i = 0;
    for j in 0..say {
        let g = |x: usize| u32a(c, 8 + j * 12 + x * 4);
        let bas = g(0)?.max(1) as usize - 1;
        let son = if j + 1 < say { u32a(c, 8 + (j + 1) * 12)? as usize - 1 } else { yerler.len() };
        if g(2)? != 1 {
            return None;
        }
        for p in yerler.get(bas..son.min(yerler.len()))? {
            let mut y = *p;
            for x in l.iter_mut().skip(i).take(g(1)? as usize) {
                x.yer = y;
                y += x.boy as u64;
                i += 1;
            }
        }
    }
    if i < n || l.iter().any(|x| x.yer + x.boy as u64 > boy) {
        return None;
    }
    // Başlangıç kayması
    if let Some(e) = bul(t, &[b"edts", b"elst"]) {
        let (mut bos, mut kayma) = (0.0, None);
        for j in 0..u32a(e, 4)? as usize {
            let (s, m) = if e[0] == 1 { (u64a(e, 8 + j * 20)?, u64a(e, 16 + j * 20)? as i64) } else { (u32a(e, 8 + j * 12)? as u64, u32a(e, 12 + j * 12)? as i32 as i64) };
            match (m, kayma) {
                (-1, None) => bos += s as f64 / film_olcek,
                (-1, _) => {}
                (m, None) => kayma = Some(m),
                // Kendi içinde kesilmiş film: dizini farklı anlam taşır.
                _ => return None,
            }
        }
        let k = (bos * olcek as f64).round() as i64 - kayma.unwrap_or(0);
        for x in &mut l {
            x.pts += k;
        }
    }
    o.anahtar = match al(b"stss") {
        Some(s) => s.get(8..)?.chunks_exact(4).take(u32a(s, 4)? as usize).filter_map(|x| (u32a(x, 0).unwrap() as usize).checked_sub(1)).filter_map(|i| Some((l.get(i)?.pts, i))).collect(),
        None => l.iter().enumerate().map(|(i, x)| (x.pts, i)).collect(),
    };
    o.ornek = l;
    o.dizinle();
    Some(o)
}
/// Çözücünün ihtiyacı olan her şey; bit hızı gibi önemsiz alanlar dışarıda.
fn imza(stsd: &[u8]) -> Option<Vec<u8>> {
    let (ad, g) = kutular(stsd.get(8..)?).into_iter().next()?;
    if ad == *b"encv" || ad == *b"enca" {
        return None;
    }
    let mut s = ad.to_vec();
    for a in [b"avcC", b"hvcC", b"av1C", b"vpcC"] {
        if let Some(k) = g.get(78..).and_then(|g| bul(g, &[a])) {
            s.extend(&g[24..28]);
            s.extend(k);
            return Some(s);
        }
    }
    // Sesin künyesi `esds` içindeki 5 numaralı parçadadır.
    if let Some(i) = g.windows(4).position(|w| w == b"esds") {
        s.extend(g.get(16..18)?);
        s.extend(g.get(24..28)?);
        let e = g.get(i + 8..)?;
        let mut i = 0;
        while i < e.len() {
            let et = e[i];
            i += 1;
            let mut n = 0usize;
            while let Some(b) = e.get(i) {
                i += 1;
                n = n << 7 | (*b & 127) as usize;
                if b & 128 == 0 {
                    break;
                }
            }
            match et {
                3 => i += 3,
                4 => i += 13,
                5 => {
                    s.extend(e.get(i..i + n)?);
                    break;
                }
                _ => i += n.max(1),
            }
        }
        return Some(s);
    }
    s.extend(g);
    Some(s)
}

fn kutu(ad: &[u8; 4], ic: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(ic.len() + 8);
    v.extend((ic.len() as u32 + 8).to_be_bytes());
    v.extend(ad);
    v.extend(ic);
    v
}
fn kutu_l(ad: &[u8; 4], l: &[Vec<u8>]) -> Vec<u8> {
    kutu(ad, &l.concat())
}
/// Sürüm/bayrak ve sayılardan oluşan kutu.
fn sayili(ad: &[u8; 4], bas: u32, l: impl IntoIterator<Item = u32>) -> Vec<u8> {
    kutu(ad, &std::iter::once(bas).chain(l).flat_map(u32::to_be_bytes).collect::<Vec<_>>())
}
/// Art arda gelen aynı değerleri (adet, değer) çiftlerine toplar.
fn topla(l: impl Iterator<Item = u32>) -> Vec<u32> {
    let mut v: Vec<u32> = vec![0];
    for x in l {
        match v[..] {
            [_, .., n, y] if y == x && v.len() > 2 => {
                let i = v.len() - 2;
                v[i] = n + 1;
            }
            _ => v.extend([1, x]),
        }
    }
    v[0] = (v.len() as u32 - 1) / 2;
    v
}

/// Kaynaktan alınacak parça: dosya sırası, başı ve sonu (saniye).
pub type Aralik = (usize, f64, f64);

struct Cikan {
    dosya: usize,
    yer: u64,
    boy: u32,
    dts: i64,
    pts: i64,
    sure: u32,
    anahtar: bool,
}
/// Yeni izin örnekleri; sonuncu değer iz süresi.
fn goruntu_sec(f: &[&Mp4], l: &[Aralik], olcek: u32) -> (Vec<Cikan>, i64) {
    let (mut c, mut t) = (Vec::<Cikan>::new(), 0i64);
    for &(d, a, b) in l {
        let Some(g) = &f[d].goruntu else { continue };
        let cev = |x: i64| if g.olcek == olcek { x } else { (x as i128 * olcek as i128 / g.olcek as i128) as i64 };
        let x = (a * g.olcek as f64).round() as i64;
        let Some(&(p0, i0)) = g.anahtar.iter().min_by_key(|k| (k.0 - x).abs()) else { continue };
        let (p1, i1) = g.bitis(b);
        if i1 <= i0 {
            continue;
        }
        let d0 = g.ornek[i0].dts;
        let mut anahtar = g.anahtar.iter().map(|k| k.1).filter(|i| (i0..i1).contains(i)).collect::<Vec<_>>();
        anahtar.sort_unstable();
        // Anahtardan önce gösterilen kareler önceki parçaya bağlıdır, alınmaz.
        for (i, o) in g.ornek[i0..i1].iter().enumerate().filter(|(_, o)| o.pts >= p0) {
            let dts = (t + cev(o.dts - d0)).max(c.last().map_or(0, |s| s.dts + 1));
            c.push(Cikan { dosya: d, yer: o.yer, boy: o.boy, dts, pts: t + cev(o.pts - p0), sure: 0, anahtar: anahtar.binary_search(&(i0 + i)).is_ok() });
        }
        t += cev(p1 - p0);
    }
    for i in 0..c.len() {
        c[i].sure = (c.get(i + 1).map_or(t.max(c[i].dts + 1), |s| s.dts) - c[i].dts).max(1) as u32;
    }
    (c, t)
}
/// `uzun`: görüntü parçalarının yeni filmdeki başlangıçları (saniye). Son değerler: sessiz baş, atlanan baş, süre.
fn ses_sec(f: &[&Mp4], l: &[Aralik], olcek: u32) -> (Vec<Cikan>, i64, i64, i64) {
    let mut c = Vec::<Cikan>::new();
    let (mut t, mut kalem) = (0.0f64, 0i64);
    let (mut bos, mut atla) = (0, 0);
    for &(d, a, b) in l {
        if let Some(s) = &f[d].ses {
            let sn = |x: i64| x as f64 / olcek as f64;
            let hedef = (t * olcek as f64).round() as i64;
            let kay = (a * olcek as f64).round() as i64;
            let mut i = s.ornek.partition_point(|o| sn(o.pts + o.sure as i64 / 2) < a);
            let ilk = c.is_empty();
            // Çözücü ilk paketi ısınma için kullanır: bir önceki paket de alınır, gösterilmez.
            if ilk && i > 0 {
                i -= 1;
            }
            for o in s.ornek[i..].iter().take_while(|o| sn(o.pts + o.sure as i64 / 2) < b) {
                let yer = hedef + o.pts - kay;
                if let Some(son) = c.last_mut() {
                    // Parçanın başı yarım paketten çok kaymaz; aralık önceki pakete eklenir.
                    if yer - kalem > o.sure as i64 / 2 {
                        son.sure += (yer - kalem) as u32;
                        kalem = yer;
                    } else if kalem - yer > o.sure as i64 / 2 + 1 {
                        continue;
                    }
                } else if yer > 0 {
                    bos = yer;
                    kalem = yer;
                } else {
                    atla = -yer;
                    kalem = yer;
                }
                c.push(Cikan { dosya: d, yer: o.yer, boy: o.boy, dts: kalem, pts: kalem, sure: o.sure, anahtar: true });
                kalem += o.sure as i64;
            }
        }
        t += b - a;
    }
    (c, bos, atla, kalem - bos)
}

/// Mevcut dönüşe `don` çeyrek tur ekler.
fn cevrik(iz: &Iz, don: u32) -> Vec<u8> {
    if don % 4 == 0 || iz.matris.len() < 36 {
        return iz.matris.clone();
    }
    let g = |i: usize| u32a(&iz.matris, i * 4).unwrap() as i32;
    let eski = match (g(0).signum(), g(1).signum()) {
        (0, 1) => 1,
        (-1, 0) => 2,
        (0, -1) => 3,
        _ => 0,
    };
    let (w, h) = (u32a(&iz.en_boy, 0).unwrap(), u32a(&iz.en_boy, 4).unwrap());
    const B: u32 = 0x10000;
    const E: u32 = B.wrapping_neg();
    let (a, b, c, d, x, y) = match (eski + don) % 4 {
        0 => (B, 0, 0, B, 0, 0),
        1 => (0, B, E, 0, h, 0),
        2 => (E, 0, 0, E, w, h),
        _ => (0, E, B, 0, 0, w),
    };
    [a, b, 0, c, d, 0, x, y, 0x4000_0000].into_iter().flat_map(u32::to_be_bytes).collect()
}

const FILM: u32 = 10_000;
struct YeniIz<'a> {
    kaynak: &'a Iz,
    video: bool,
    c: Vec<Cikan>,
    bos: i64,
    atla: i64,
    sure: i64,
    /// Her öbek: ilk örnek, örnek sayısı.
    obek: Vec<(usize, u32)>,
    yer: Vec<u64>,
}
impl YeniIz<'_> {
    fn trak(&self, no: u32, don: u32) -> Vec<u8> {
        let o = self.kaynak.olcek;
        let film = |x: i64| (x.max(0) as u128 * FILM as u128 / o as u128) as u32;
        let toplam = film(self.sure - self.atla + self.bos);
        let mut tkhd: Vec<u8> = [3u32, 0, 0, no, 0, toplam, 0, 0, 0, if self.video { 0 } else { 0x0100_0000 }].into_iter().flat_map(u32::to_be_bytes).collect();
        tkhd.extend(cevrik(self.kaynak, don));
        tkhd.extend(self.kaynak.en_boy);
        let mut e = vec![];
        if self.bos > 0 {
            e.extend([film(self.bos), u32::MAX, 0x10000]);
        }
        e.extend([film(self.sure - self.atla), self.atla as u32, 0x10000]);
        let elst = sayili(b"elst", 0, std::iter::once(e.len() as u32 / 3).chain(e));
        let uzun: i64 = self.c.iter().map(|c| c.sure as i64).sum();
        let mut mdhd = if uzun > u32::MAX as i64 {
            [1 << 24, 0, 0, 0, 0, o, (uzun >> 32) as u32, uzun as u32].into_iter().flat_map(u32::to_be_bytes).collect::<Vec<_>>()
        } else {
            [0, 0, 0, o, uzun as u32].into_iter().flat_map(u32::to_be_bytes).collect()
        };
        mdhd.extend(self.kaynak.dil.to_be_bytes());
        mdhd.extend([0, 0]);
        let mut hdlr = vec![0u8; 8];
        hdlr.extend(if self.video { b"vide" } else { b"soun" });
        hdlr.extend([0u8; 12]);
        hdlr.extend(if self.video { &b"VideoHandler\0"[..] } else { b"SoundHandler\0" });
        let mut st = vec![self.kaynak.stsd.clone(), sayili(b"stts", 0, topla(self.c.iter().map(|c| c.sure)))];
        if self.c.iter().any(|c| c.pts != c.dts) {
            st.push(sayili(b"ctts", 0, topla(self.c.iter().map(|c| (c.pts - c.dts) as u32))));
        }
        if self.c.iter().any(|c| !c.anahtar) {
            let l: Vec<u32> = self.c.iter().enumerate().filter(|c| c.1.anahtar).map(|c| c.0 as u32 + 1).collect();
            st.push(sayili(b"stss", 0, std::iter::once(l.len() as u32).chain(l)));
        }
        let mut sc = vec![];
        for (i, o) in self.obek.iter().enumerate() {
            if i == 0 || self.obek[i - 1].1 != o.1 {
                sc.extend([i as u32 + 1, o.1, 1]);
            }
        }
        st.push(sayili(b"stsc", 0, std::iter::once(sc.len() as u32 / 3).chain(sc)));
        st.push(sayili(b"stsz", 0, [0, self.c.len() as u32].into_iter().chain(self.c.iter().map(|c| c.boy))));
        // Dizin boyu yerlere bağlı kalmasın diye hep 64 bit değil: küçük dosyada herkesin okuduğu biçim.
        st.push(if self.yer.last().is_some_and(|y| *y > u32::MAX as u64 - (1 << 28)) {
            sayili(b"co64", 0, std::iter::once(self.yer.len() as u32).chain(self.yer.iter().flat_map(|y| [(y >> 32) as u32, *y as u32])))
        } else {
            sayili(b"stco", 0, std::iter::once(self.yer.len() as u32).chain(self.yer.iter().map(|y| *y as u32)))
        });
        let ust = if self.video { sayili(b"vmhd", 1, [0, 0]) } else { sayili(b"smhd", 0, [0]) };
        let dinf = kutu(b"dinf", &sayili(b"dref", 0, [1, 12, u32::from_be_bytes(*b"url "), 1]));
        let minf = kutu_l(b"minf", &[ust, dinf, kutu_l(b"stbl", &st)]);
        kutu_l(b"trak", &[kutu(b"tkhd", &tkhd), kutu(b"edts", &elst), kutu_l(b"mdia", &[kutu(b"mdhd", &mdhd), kutu(b"hdlr", &hdlr), minf])])
    }
}

#[derive(Clone, Copy, Default)]
pub struct Secenek {
    pub don: u32,
    pub sessiz: bool,
    pub yalniz_ses: bool,
}
/// Aralıkları uç uca ekleyip `cik`e yazar. Kareler ve ses bayt bayt aynıdır.
pub fn yaz(f: &[&Mp4], l: &[Aralik], s: Secenek, cik: &Path, pay: &Pay) -> Result<(), String> {
    let e = |e: std::io::Error| e.to_string();
    let mut izler = vec![];
    let ilk = f[l.first().ok_or("boş")?.0];
    if let Some(g) = ilk.goruntu.as_ref().filter(|_| !s.yalniz_ses) {
        let (mut c, sure) = goruntu_sec(f, l, g.olcek);
        // Kareler çözülmeden gösterilemez: gereken gecikme başta bir kez verilir.
        let gec = c.iter().map(|c| c.dts - c.pts).max().unwrap_or(0).max(0);
        c.iter_mut().for_each(|c| c.pts += gec);
        izler.push(YeniIz { kaynak: g, video: true, c, bos: 0, atla: gec, sure: sure + gec, obek: vec![], yer: vec![] });
    }
    if let Some(k) = l.iter().find_map(|a| f[a.0].ses.as_ref()).filter(|_| !s.sessiz) {
        let (c, bos, atla, sure) = ses_sec(f, l, k.olcek);
        izler.push(YeniIz { kaynak: k, video: false, c, bos, atla, sure: sure + atla, obek: vec![], yer: vec![] });
    }
    izler.retain(|i| !i.c.is_empty());
    if izler.is_empty() {
        return Err("boş".into());
    }
    // Yarım saniyelik öbekler sırayla: (iz, ilk örnek, sayı)
    let mut sira = vec![];
    let mut nerede = vec![0usize; izler.len()];
    let mut t = 0.5;
    while izler.iter().zip(&nerede).any(|(i, n)| *n < i.c.len()) {
        for (z, i) in izler.iter_mut().enumerate() {
            let bas = nerede[z];
            let son = bas + i.c[bas..].iter().take_while(|c| (c.dts as f64) < t * i.kaynak.olcek as f64).count();
            if son > bas {
                i.obek.push((bas, (son - bas) as u32));
                sira.push((z, bas, son));
                nerede[z] = son;
            }
        }
        t += 0.5;
    }
    let veri: u64 = izler.iter().flat_map(|i| &i.c).map(|c| c.boy as u64).sum();
    let ftyp = if s.yalniz_ses {
        kutu(b"ftyp", b"M4A \0\0\x02\0M4A mp42isom")
    } else if ilk.ftyp.len() >= 8 {
        kutu(b"ftyp", &ilk.ftyp)
    } else {
        kutu(b"ftyp", b"qt  \0\0\0\0qt  ")
    };
    let dizin = |izler: &[YeniIz]| {
        let sure = izler.iter().map(|i| ((i.sure - i.atla + i.bos).max(0) as u128 * FILM as u128 / i.kaynak.olcek as u128) as u32).max().unwrap_or(0);
        let m = [0, ilk.tarih, ilk.tarih, FILM, sure, 0x10000, 0x0100_0000, 0, 0, 0x10000, 0, 0, 0, 0x10000, 0, 0, 0, 0x4000_0000, 0, 0, 0, 0, 0, 0, izler.len() as u32 + 1];
        let mut l = vec![kutu(b"mvhd", &m.into_iter().flat_map(u32::to_be_bytes).collect::<Vec<_>>())];
        l.extend(izler.iter().enumerate().map(|(i, z)| z.trak(i as u32 + 1, s.don)));
        kutu_l(b"moov", &l)
    };
    // Dizin başta durur: iki kez kurulur, ilki yalnız boyunu ölçer.
    let mut kur = |bas: u64| {
        izler.iter_mut().for_each(|i| i.yer.clear());
        let mut y = bas;
        for &(z, a, b) in &sira {
            izler[z].yer.push(y);
            y += izler[z].c[a..b].iter().map(|c| c.boy as u64).sum::<u64>();
        }
        dizin(&izler)
    };
    let uc = ftyp.len() as u64 + 16;
    let boy = kur(uc + (1 << 20)).len() as u64;
    let boy = kur(uc + boy).len() as u64;
    let moov = kur(uc + boy);
    if moov.len() as u64 != boy {
        return Err("dizin".into());
    }
    let mut o = BufWriter::with_capacity(1 << 20, File::create(cik).map_err(e)?);
    o.write_all(&ftyp).map_err(e)?;
    o.write_all(&moov).map_err(e)?;
    o.write_all(&1u32.to_be_bytes()).map_err(e)?;
    o.write_all(b"mdat").map_err(e)?;
    o.write_all(&(veri + 16).to_be_bytes()).map_err(e)?;
    pay.toplam((veri / 1024 + 1) as _);
    let mut acik: Vec<Option<File>> = f.iter().map(|_| None).collect();
    let mut yazilan = 0u64;
    let mut ara = vec![];
    for (z, a, b) in sira {
        let c = &izler[z].c[a..b];
        let mut i = 0;
        while i < c.len() {
            // Kaynakta yan yana duranlar tek seferde okunur.
            let mut n = c[i].boy as u64;
            let mut j = i + 1;
            while j < c.len() && c[j].dosya == c[i].dosya && c[j].yer == c[i].yer + n && n < 8 << 20 {
                n += c[j].boy as u64;
                j += 1;
            }
            let d = c[i].dosya;
            if acik[d].is_none() {
                acik[d] = Some(File::open(&f[d].yol).map_err(e)?);
            }
            let k = acik[d].as_mut().unwrap();
            k.seek(SeekFrom::Start(c[i].yer)).map_err(e)?;
            ara.resize(n as usize, 0);
            k.read_exact(&mut ara).map_err(e)?;
            o.write_all(&ara).map_err(e)?;
            yazilan += n;
            i = j;
        }
        if pay.durdu() {
            return Err("durdu".into());
        }
        pay.yapilan.store((yazilan / 1024) as _, Relaxed);
    }
    o.into_inner().map_err(|e| e.to_string())?.sync_all().map_err(e)
}