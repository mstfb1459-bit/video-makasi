//! Kaydetme: ne yazılacağının hesabı ve arka plandaki yazma işi.

use corseus_ortak::{
    depo::Pay,
    dil::iki,
    dosya,
    film::{self, KareOkur, Kunye},
    ikif, kodla,
    mp4::{self, Mp4},
};
use std::{
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    sync::Arc,
};

use crate::oynat::Aralik;

/// Diskteki bir film; şeritteki parçalar buna sırasıyla bağlıdır.
#[derive(Clone)]
pub struct Film {
    pub yol: PathBuf,
    pub kunye: Kunye,
    pub mp4: Option<Arc<Mp4>>,
    pub boyut: u64,
}
pub fn film_oku(yol: &Path) -> Option<Film> {
    let mp4 = Mp4::oku(yol).map(Arc::new);
    let iz = mp4.as_ref().and_then(|m| m.goruntu.as_ref());
    let mut kunye = match KareOkur::ac(yol) {
        Some(k) => k.bilgi,
        // Windows çözemese de kayıpsız kesilebilir.
        None => {
            let g = iz?;
            let [en, boy] = g.olcu();
            Kunye { sure: g.son(), en: en.max(2), boy: boy.max(2), fps: g.fps().clamp(1.0, 240.0), ses: mp4.as_ref()?.ses.is_some() }
        }
    };
    if let Some(g) = iz {
        kunye.sure = g.son();
    }
    (kunye.sure > 0.1).then(|| Film { yol: yol.into(), kunye, mp4, boyut: std::fs::metadata(yol).map_or(0, |m| m.len()) })
}

#[derive(Clone, PartialEq)]
pub struct Parca {
    pub film: usize,
    pub bas: f64,
    pub son: f64,
    pub atik: bool,
}
impl Parca {
    pub fn boy(&self) -> f64 {
        self.son - self.bas
    }
}
#[derive(Clone, Copy, PartialEq)]
pub enum Cikti {
    Tek,
    Ayri,
    Ses,
}
/// Kaydedilecek (ve çalınacak) aralıklar.
#[derive(Default, Clone)]
pub struct Plan {
    pub aralik: Vec<Aralik>,
    /// Her aralığın kapsadığı parçalar.
    pub sahip: Vec<Vec<usize>>,
    pub kayipsiz: bool,
    /// Kayıpsız kesimde başlangıç en çok bu kadar oynadı.
    pub kayma: f64,
}
impl Plan {
    pub fn yap(f: &[Film], l: &[Parca], kayipsiz: bool, cikti: Cikti) -> Self {
        let mut p = Plan::default();
        for (i, x) in l.iter().enumerate().filter(|x| !x.1.atik) {
            // Bölünmüş ama ayrılmamış parçalar tek parça sayılır.
            if let (Some(a), Some(s)) = (p.aralik.last_mut(), p.sahip.last_mut()) {
                if cikti != Cikti::Ayri && a.0 == x.film && s.last() == Some(&i.wrapping_sub(1)) && (a.2 - x.bas).abs() < 1e-6 {
                    a.2 = x.son;
                    s.push(i);
                    continue;
                }
            }
            p.aralik.push((x.film, x.bas, x.son));
            p.sahip.push(vec![i]);
        }
        let m = |i: usize| f[i].mp4.as_ref();
        let ilk = p.aralik.first().and_then(|a| m(a.0));
        let uyar = |i: usize| m(i).zip(ilk).is_some_and(|(a, b)| Arc::ptr_eq(a, b) || b.uyar(a));
        p.kayipsiz = match cikti {
            Cikti::Ses => p.aralik.iter().all(|a| uyar(a.0) && m(a.0).is_some_and(|m| m.m4a_olur())),
            Cikti::Tek => kayipsiz && p.aralik.iter().all(|a| uyar(a.0)),
            Cikti::Ayri => kayipsiz && p.aralik.iter().all(|a| m(a.0).is_some()),
        };
        if p.kayipsiz && cikti != Cikti::Ses {
            for a in &mut p.aralik {
                let Some(g) = f[a.0].mp4.as_ref().and_then(|m| m.goruntu.as_ref()) else { continue };
                let (b, s) = (a.1, g.son_otur(a.2));
                // Kalacak yer eksilmesin: önceki anahtar kare, çok yakınsa sonraki.
                let [once, sonra] = g.komsu(b);
                let y = if sonra - b < 0.1 && sonra < s - 0.05 { sonra } else { once };
                p.kayma = p.kayma.max((y - b).abs());
                (a.1, a.2) = (y, s);
            }
        }
        p
    }
    pub fn sure(&self) -> f64 {
        self.aralik.iter().map(|a| a.2 - a.1).sum()
    }
    /// Çıkan videonun anından parça ve filmdeki an.
    pub fn parcada(&self, l: &[Parca], t: f64) -> Option<(usize, f64)> {
        let mut t = t.max(0.0);
        let n = self.aralik.len();
        for (g, a) in self.aralik.iter().enumerate() {
            let d = a.2 - a.1;
            if t < d || g + 1 == n {
                let x = a.1 + t.min(d);
                let s = &self.sahip[g];
                let i = s.iter().copied().find(|i| x < l[*i].son).or(s.last().copied())?;
                return Some((i, x.clamp(l[i].bas, l[i].son)));
            }
            t -= d;
        }
        None
    }
    /// Parçadaki andan çıkan videonun anına; atılacak parçada sonraki kalanın başı.
    pub fn cikista(&self, i: usize, t: f64) -> f64 {
        let mut top = 0.0;
        for (a, s) in self.aralik.iter().zip(&self.sahip) {
            if s.contains(&i) {
                return top + (t - a.1).clamp(0.0, a.2 - a.1);
            }
            if s[0] > i {
                return top;
            }
            top += a.2 - a.1;
        }
        top
    }
}

pub struct Biten {
    pub yollar: Vec<PathBuf>,
    pub bayt: u64,
    pub sure: f64,
}
pub struct Siparis {
    pub film: Vec<Film>,
    pub plan: Plan,
    pub cikti: Cikti,
    pub don: u32,
    pub sessiz: bool,
    pub cik: PathBuf,
}
fn hiz(f: &Film, en: u32, boy: u32, fps: f64) -> u32 {
    let b = en as f64 * boy as f64 * fps;
    let kaynak = f.boyut as f64 * 8.0 / f.kunye.sure;
    (kaynak * 1.25).clamp(b * 0.07, b * 0.25).clamp(400_000.0, 80_000_000.0) as u32
}
fn goruntu(f: &Film, don: u32) -> kodla::Goruntu {
    let k = &f.kunye;
    let (en, boy) = if don % 2 == 1 { (k.boy, k.en) } else { (k.en, k.boy) };
    let (uz, kisa) = (en.max(boy) as f64, en.min(boy) as f64);
    let o = (4096.0 / uz).min(2304.0 / kisa).min(1.0);
    let [en, boy] = [en, boy].map(|x| ((x as f64 * o / 2.0).round() as u32 * 2).max(16));
    let fps = k.fps.min(60.0);
    kodla::Goruntu { en, boy, fps, hiz: hiz(f, en, boy, fps) }
}
fn bos_yer(y: &Path) -> u64 {
    let k: Vec<u16> = y.parent().unwrap_or(y).as_os_str().encode_wide().chain([0]).collect();
    let mut n = 0u64;
    let tamam = unsafe { windows_sys::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(k.as_ptr(), &mut n, std::ptr::null_mut(), std::ptr::null_mut()) };
    if tamam == 0 { u64::MAX } else { n }
}
impl Siparis {
    fn tahmin(&self) -> f64 {
        let ses = self.cikti == Cikti::Ses;
        self.plan
            .aralik
            .iter()
            .map(|a| {
                let (f, d) = (&self.film[a.0], a.2 - a.1);
                match (ses, self.plan.kayipsiz) {
                    (true, _) => d * 40_000.0,
                    (_, true) => f.boyut as f64 * d / f.kunye.sure,
                    _ => d * (goruntu(f, self.don).hiz as f64 / 8.0 + 24_000.0),
                }
            })
            .sum()
    }
    pub fn yap(self, pay: &Pay) -> Result<Biten, String> {
        let ayni = |a: &Path, b: &Path| a == b || std::fs::canonicalize(a).ok().zip(std::fs::canonicalize(b).ok()).is_some_and(|(a, b)| a == b);
        if self.film.iter().any(|f| ayni(&f.yol, &self.cik)) {
            return Err(iki("asıl videonun üstüne yazılmaz, başka bir ad ver", "the original video is never overwritten, pick another name").into());
        }
        if bos_yer(&self.cik) as f64 <= self.tahmin() * 1.05 + 4e6 {
            return Err(iki("diskte yeterli yer yok", "there isn't enough free space on the disk").into());
        }
        let l = &self.plan.aralik;
        let coklu = self.cikti == Cikti::Ayri && l.len() > 1;
        let gruplar: Vec<&[Aralik]> = if coklu { l.chunks(1).collect() } else { vec![&l[..]] };
        let uz = dosya::uzanti(&self.cik);
        let govde = self.cik.file_stem().unwrap_or_default().to_string_lossy().into_owned();
        let mut b = Biten { yollar: vec![], bayt: 0, sure: self.plan.sure() };
        for (i, g) in gruplar.iter().enumerate() {
            let hedef = if coklu { dosya::benzersiz(&self.cik.with_file_name(format!("{govde} {}.{uz}", i + 1))) } else { self.cik.clone() };
            // Yarım kalan iş asıl adı hiç almaz.
            let ara = dosya::benzersiz(&self.cik.with_file_name(format!("{govde}.yarim.{uz}")));
            if coklu {
                pay.de(ikif!("{} / {}. video", "Video {} of {}", i + 1, gruplar.len()));
            }
            let s = self.bir(g, &ara, pay).and_then(|_| std::fs::rename(&ara, &hedef).map_err(|e| e.to_string()));
            if let Err(e) = s {
                let _ = std::fs::remove_file(&ara);
                for y in &b.yollar {
                    let _ = std::fs::remove_file(y);
                }
                return Err(e);
            }
            b.bayt += std::fs::metadata(&hedef).map_or(0, |m| m.len());
            b.yollar.push(hedef);
        }
        Ok(b)
    }
    fn bir(&self, l: &[Aralik], ara: &Path, pay: &Pay) -> Result<(), String> {
        let ses = self.cikti == Cikti::Ses;
        if self.plan.kayipsiz {
            let mut sira: Vec<usize> = vec![];
            let l: Vec<Aralik> = l
                .iter()
                .map(|a| {
                    let i = sira.iter().position(|s| *s == a.0).unwrap_or_else(|| {
                        sira.push(a.0);
                        sira.len() - 1
                    });
                    (i, a.1, a.2)
                })
                .collect();
            let f: Vec<&Mp4> = sira.iter().filter_map(|i| self.film[*i].mp4.as_deref()).collect();
            return mp4::yaz(&f, &l, mp4::Secenek { don: self.don, sessiz: self.sessiz && !ses, yalniz_ses: ses }, ara, pay);
        }
        film::hazirla();
        let p: Vec<_> = l.iter().map(|a| kodla::Parca { yol: &self.film[a.0].yol, bas: a.1, son: a.2 }).collect();
        let sesli = ses || !self.sessiz && l.iter().any(|a| self.film[a.0].kunye.ses);
        kodla::kodla(&p, (!ses).then(|| goruntu(&self.film[l[0].0], self.don)), sesli, self.don, ara, pay)
    }
}

#[cfg(test)]
mod sina {
    use super::*;
    fn p(film: usize, bas: f64, son: f64, atik: bool) -> Parca {
        Parca { film, bas, son, atik }
    }
    fn f() -> Film {
        Film { yol: "a.mkv".into(), kunye: Kunye { sure: 10.0, en: 640, boy: 360, fps: 30.0, ses: true }, mp4: None, boyut: 1 << 20 }
    }
    #[test]
    fn plan_parcalari_birlestirir() {
        let l = [p(0, 0.0, 2.0, false), p(0, 2.0, 4.0, false), p(0, 4.0, 6.0, true), p(0, 6.0, 10.0, false)];
        let a = Plan::yap(&[f()], &l, false, Cikti::Tek);
        assert_eq!(a.aralik, [(0, 0.0, 4.0), (0, 6.0, 10.0)]);
        assert_eq!(a.sure(), 8.0);
        assert_eq!(a.parcada(&l, 3.0), Some((1, 3.0)));
        assert_eq!(a.parcada(&l, 5.0), Some((3, 7.0)));
        assert_eq!(a.parcada(&l, 99.0), Some((3, 10.0)));
        assert_eq!(a.cikista(2, 5.0), 4.0);
        assert_eq!(a.cikista(3, 7.0), 5.0);
        assert_eq!(Plan::yap(&[f()], &l, false, Cikti::Ayri).aralik.len(), 3);
    }
    #[test]
    fn yer_degisen_parca_birlesmez() {
        let l = [p(0, 2.0, 4.0, false), p(0, 0.0, 2.0, false)];
        let a = Plan::yap(&[f()], &l, true, Cikti::Tek);
        assert_eq!(a.aralik.len(), 2);
        assert!(!a.kayipsiz);
        assert_eq!(a.cikista(1, 1.0), 3.0);
    }
}