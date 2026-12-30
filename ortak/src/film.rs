//! Filmden kare: Windows'un kendi çözücüleriyle istenen anın resmini verir.
//! Her okuyucu tek iş parçacığında kalır.
use fast_image_resize::{images::Image, images::ImageRef, FilterType, PixelType, ResizeAlg, ResizeOptions, Resizer};
use image::{imageops, RgbImage};
use std::{path::Path, ptr::null_mut};
use windows::{
    core::{Result, GUID, HSTRING},
    Win32::{Media::MediaFoundation::*, System::Com::*},
};

pub const UZANTILAR: &[&str] = &["mp4", "mov", "mkv", "avi", "wmv", "webm", "m4v", "mpg", "mpeg", "ts", "m2ts", "3gp", "flv"];
pub const SUZGEC: &str = "*.mp4;*.mov;*.mkv;*.avi;*.wmv;*.webm;*.m4v;*.mpg;*.mpeg;*.ts;*.m2ts;*.3gp;*.flv";

const SES: u32 = 0xFFFF_FFFD;
const GORUNTU: u32 = 0xFFFF_FFFC;
const DOSYA: u32 = 0xFFFF_FFFF;
const YON: GUID = GUID::from_u128(0xc380465d_2271_428c_9b83_ecea3b4a85c1);

#[derive(Clone, Copy, Debug, Default)]
pub struct Kunye {
    pub sure: f64,
    /// Ekranda göründüğü boy (dönük çekim ve piksel oranı hesaba katılmış).
    pub en: u32,
    pub boy: u32,
    pub fps: f64,
    pub ses: bool,
}

/// Bu iş parçacığını film okumaya hazırlar.
pub fn hazirla() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let _ = MFStartup(MF_VERSION, MFSTARTUP_LITE);
    }
}

/// Resmin bir parçasını istenen boya getirir. `alan`: x, y, en, boy (piksel).
pub fn boyla(v: &[u8], en: u32, boy: u32, alan: [f64; 4], cik: [u32; 2]) -> Option<RgbImage> {
    if alan == [0.0, 0.0, en as f64, boy as f64] && cik == [en, boy] {
        return RgbImage::from_raw(en, boy, v.to_vec());
    }
    let k = ImageRef::new(en, boy, v, PixelType::U8x3).ok()?;
    let mut h = Image::new(cik[0].max(1), cik[1].max(1), PixelType::U8x3);
    let s = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::CatmullRom)).crop(alan[0], alan[1], alan[2], alan[3]);
    Resizer::new().resize(&k, &mut h, &s).ok()?;
    RgbImage::from_raw(cik[0].max(1), cik[1].max(1), h.into_vec())
}

struct Duzen {
    adim: usize,
    satir: usize,
    x: usize,
    y: usize,
    en: usize,
    boy: usize,
    don: u32,
    ters: bool,
    hd: bool,
    par: f64,
}
pub struct KareOkur {
    r: IMFSourceReader,
    rgb: bool,
    d: Duzen,
    pub bilgi: Kunye,
    simdi: Option<(f64, IMFMediaBuffer)>,
    sonra: Option<(f64, IMFMediaBuffer)>,
    bitti: bool,
    ara: Vec<u8>,
    kayma: f64,
}
/// Windows, MP4 içindeki başlangıç kaymasını yanlış yorumlar: ilk örneğin gerçek anı dosyadan okunur.
fn gercek_ilk(yol: &Path, ses: bool) -> Option<f64> {
    if !["mp4", "mov", "m4v", "3gp", "m4a"].iter().any(|u| yol.extension().is_some_and(|e| e.eq_ignore_ascii_case(u))) {
        return None;
    }
    let m = crate::mp4::Mp4::oku(yol)?;
    if ses { m.ses } else { m.goruntu }.map(|i| i.ilk())
}
impl KareOkur {
    pub fn ac(yol: &Path) -> Option<Self> {
        hazirla();
        [false, true].into_iter().find_map(|rgb| {
            let mut o = Self::dene(yol, rgb).ok()?;
            // Açılıp da tek kare vermeyen dosya açılmamış sayılır.
            (o.kare(0.0) && o.resim([0.0, 0.0, 1.0, 1.0], [8, 8]).is_some()).then_some(o)
        }).map(|mut o| {
            if let Some(g) = gercek_ilk(yol, false) {
                o.kayma = o.zaman() - g;
                for s in [&mut o.simdi, &mut o.sonra].into_iter().flatten() {
                    s.0 -= o.kayma;
                }
            }
            o
        })
    }
    fn dene(yol: &Path, rgb: bool) -> Result<Self> {
        unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 1)?;
            let a = a.unwrap();
            if rgb {
                a.SetUINT32(&MF_SOURCE_READER_ENABLE_VIDEO_PROCESSING, 1)?;
            }
            let r = MFCreateSourceReaderFromURL(&HSTRING::from(yol), &a)?;
            r.SetStreamSelection(0xFFFF_FFFE, false)?;
            r.SetStreamSelection(GORUNTU, true)?;
            let t = MFCreateMediaType()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
            t.SetGUID(&MF_MT_SUBTYPE, if rgb { &MFVideoFormat_RGB32 } else { &MFVideoFormat_NV12 })?;
            r.SetCurrentMediaType(GORUNTU, None, &t)?;
            let d = duzen(&r, rgb)?;
            let sure = r.GetPresentationAttribute(DOSYA, &MF_PD_DURATION).ok().and_then(|v| u64::try_from(&v).ok()).map_or(0.0, |v| v as f64 / 1e7);
            let f = r.GetCurrentMediaType(GORUNTU)?.GetUINT64(&MF_MT_FRAME_RATE).unwrap_or(30 << 32 | 1);
            let fps = ((f >> 32) as f64 / (f as u32).max(1) as f64).clamp(1.0, 240.0);
            let en = (d.en as f64 * d.par).round().max(1.0) as u32;
            let (en, boy) = if d.don % 2 == 1 { (d.boy as u32, en) } else { (en, d.boy as u32) };
            let ses = r.GetNativeMediaType(SES, 0).is_ok();
            Ok(Self { r, rgb, d, bilgi: Kunye { sure, en, boy, fps, ses }, simdi: None, sonra: None, bitti: false, ara: vec![], kayma: 0.0 })
        }
    }
    fn git(&mut self, t: f64) {
        (self.simdi, self.sonra, self.bitti) = (None, None, false);
        let _ = unsafe { self.r.SetCurrentPosition(&GUID::zeroed(), &(((t + self.kayma).max(0.0) * 1e7) as i64).into()) };
    }
    fn oku(&mut self) -> Option<(f64, IMFMediaBuffer)> {
        loop {
            let (mut bayrak, mut t, mut s) = (0u32, 0i64, None);
            unsafe { self.r.ReadSample(GORUNTU, 0, None, Some(&mut bayrak), Some(&mut t), Some(&mut s)).ok()? };
            if bayrak & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
                self.d = duzen(&self.r, self.rgb).ok()?;
            }
            if let Some(s) = s {
                return Some((t as f64 / 1e7 - self.kayma, unsafe { s.ConvertToContiguousBuffer().ok()? }));
            }
            if bayrak & (MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0) as u32 != 0 {
                return None;
            }
        }
    }
    /// `t` anında ekranda duran kareye gelir.
    pub fn kare(&mut self, t: f64) -> bool {
        self.kare_en_cok(t, usize::MAX)
    }
    /// Aynısı, ama en çok `n` kare çözer: küçük resimlerde yakın kare yeter.
    pub fn kare_en_cok(&mut self, t: f64, n: usize) -> bool {
        let atla = match &self.simdi {
            None => t > 0.5 || self.bitti,
            Some(s) => t < s.0 - 0.001 && s.0 > 0.0 || t > s.0 + 2.0 && !self.bitti,
        };
        if atla {
            self.git(t);
        }
        self.ilerle(t, n);
        if self.simdi.is_none() && t > 0.0 {
            // Filmin sonu künyede yazandan önce geldiyse son kare kullanılır.
            self.git(t - 1.5);
            self.ilerle(t, n);
        }
        self.simdi.is_some()
    }
    fn ilerle(&mut self, t: f64, n: usize) {
        for _ in 0..n {
            if self.sonra.is_none() && !self.bitti {
                self.sonra = self.oku();
                self.bitti = self.sonra.is_none();
            }
            match &self.sonra {
                Some(s) if s.0 <= t + 0.002 || self.simdi.is_none() => self.simdi = self.sonra.take(),
                _ => break,
            }
        }
    }
    /// Uzun aramayı parçalara böler: başlatır.
    pub fn ara(&mut self, t: f64) {
        if self.simdi.as_ref().is_none_or(|s| t < s.0 - 0.001 || t > s.0 + 2.0) {
            self.git(t);
        }
    }
    /// En çok `n` kare ilerler; `t`deki kareye varınca `true`.
    pub fn sur(&mut self, t: f64, n: usize) -> bool {
        self.ilerle(t, n);
        self.bitti || self.sonra.as_ref().is_some_and(|s| s.0 > t + 0.002)
    }
    /// Önizleme için hızlı küçük resim: süzgeçsiz, doğrudan kaynaktan.
    pub fn onizle(&self, cik: [usize; 2]) -> Option<Vec<u8>> {
        let d = &self.d;
        self.kilitle(|v| {
            if v.len() < if self.rgb { d.adim * d.satir } else { d.adim * d.satir * 3 / 2 } || d.en < 2 || d.boy < 2 {
                return None;
            }
            let (kr, kgu, kgv, kb) = if d.hd { (459, 55, 136, 541) } else { (409, 100, 208, 516) };
            let yan = d.don % 2 == 1;
            let (se, sb) = if yan { (d.boy, d.en) } else { (d.en, d.boy) };
            let genis = se > cik[0] * 3 / 2;
            let mut c = Vec::with_capacity(cik[0] * cik[1] * 3);
            let sutun: Vec<usize> = (0..cik[0]).map(|i| i * se / cik[0]).collect();
            for j in 0..cik[1] {
                let j = j * sb / cik[1];
                for &i in &sutun {
                    let (x, y) = match d.don {
                        0 => (i, j),
                        1 => (j, d.boy - 1 - i),
                        2 => (d.en - 1 - i, d.boy - 1 - j),
                        _ => (d.en - 1 - j, i),
                    };
                    let (x, y) = (x.min(d.en - 2) + d.x, y.min(d.boy - 2) + d.y);
                    if self.rgb {
                        let y = if d.ters { d.satir - 1 - y } else { y };
                        let q = &v[y * d.adim + x * 4..][..3];
                        c.extend([q[2], q[1], q[0]]);
                        continue;
                    }
                    let k = y * d.adim + x;
                    let p = if genis { (v[k] as i32 + v[k + 1] as i32 + v[k + d.adim] as i32 + v[k + d.adim + 1] as i32 + 2) >> 2 } else { v[k] as i32 };
                    let p = (p - 16) * 298 + 128;
                    let q = (d.satir + y / 2) * d.adim + (x & !1);
                    let (u, w) = (v[q] as i32 - 128, v[q + 1] as i32 - 128);
                    let s = |a: i32| (a >> 8).clamp(0, 255) as u8;
                    c.extend([s(p + kr * w), s(p - kgu * u - kgv * w), s(p + kb * u)]);
                }
            }
            Some(c)
        })?
    }
    fn kilitle<T>(&self, f: impl FnOnce(&[u8]) -> T) -> Option<T> {
        kilitle(&self.simdi.as_ref()?.1, f)
    }
    /// Kodlayıcıya verilecek kare: `don` çeyrek tur ek dönüşle `cik` boyuna, gerekirse kenarı siyah.
    pub fn nv12(&mut self, cik: [u32; 2], don: u32) -> Option<Vec<u8>> {
        let (en, boy) = (cik[0] as usize, cik[1] as usize);
        let d = &self.d;
        let tur = (d.don + don) % 4;
        let ayni = if tur % 2 == 1 { d.en == boy && d.boy == en } else { d.en == en && d.boy == boy };
        if ayni && !self.rgb && (d.par - 1.0).abs() < 0.01 && d.x % 2 == 0 && d.y % 2 == 0 {
            // Yalnız yer değiştirir; renkler hiç dokunulmadan geçer.
            return self.kilitle(|v| {
                (v.len() >= d.adim * d.satir * 3 / 2).then(|| {
                    let mut c = Vec::with_capacity(en * boy * 3 / 2);
                    duzlem::<1>(&v[d.y * d.adim + d.x..], d.adim, [d.en, d.boy], tur, &mut c);
                    duzlem::<2>(&v[(d.satir + d.y / 2) * d.adim + d.x..], d.adim, [d.en / 2, d.boy / 2], tur, &mut c);
                    c
                })
            })?;
        }
        let (ge, gb) = if don % 2 == 1 { (self.bilgi.boy, self.bilgi.en) } else { (self.bilgi.en, self.bilgi.boy) };
        let o = (cik[0] as f64 / ge as f64).min(cik[1] as f64 / gb as f64);
        let k = [((ge as f64 * o).round() as u32).clamp(1, cik[0]), ((gb as f64 * o).round() as u32).clamp(1, cik[1])];
        let r = self.resim([0.0, 0.0, 1.0, 1.0], if don % 2 == 1 { [k[1], k[0]] } else { k })?;
        let r = match don % 4 {
            1 => imageops::rotate90(&r),
            2 => imageops::rotate180(&r),
            3 => imageops::rotate270(&r),
            _ => r,
        };
        Some(nv12_yap(&r, cik))
    }
    /// Eldeki karenin zamanı.
    pub fn zaman(&self) -> f64 {
        self.simdi.as_ref().map_or(-1.0, |s| s.0)
    }
    /// Eldeki kareden `kirp` (0..1, sol üst sağ alt) parçasını istenen boyda verir.
    pub fn resim(&mut self, kirp: [f32; 4], cik: [u32; 2]) -> Option<RgbImage> {
        let b = &self.simdi.as_ref()?.1;
        let k = kirp.map(|x| x.clamp(0.0, 1.0) as f64);
        let k = match self.d.don {
            1 => [k[1], 1.0 - k[2], k[3], 1.0 - k[0]],
            2 => [1.0 - k[2], 1.0 - k[3], 1.0 - k[0], 1.0 - k[1]],
            3 => [1.0 - k[3], k[0], 1.0 - k[1], k[2]],
            _ => k,
        };
        let mut ara = std::mem::take(&mut self.ara);
        let oldu = unsafe {
            let (mut p, mut n) = (null_mut(), 0);
            b.Lock(&mut p, None, Some(&mut n)).ok()?;
            let c = !p.is_null() && rgb_yap(&self.d, self.rgb, std::slice::from_raw_parts(p, n as usize), &mut ara);
            let _ = b.Unlock();
            c
        };
        let (en, boy) = (self.d.en as f64, self.d.boy as f64);
        let s = if self.d.don % 2 == 1 { [cik[1], cik[0]] } else { cik };
        let r = if oldu { boyla(&ara, self.d.en as u32, self.d.boy as u32, [k[0] * en, k[1] * boy, (k[2] - k[0]) * en, (k[3] - k[1]) * boy], s) } else { None };
        self.ara = ara;
        let r = r?;
        Some(match self.d.don {
            1 => imageops::rotate90(&r),
            2 => imageops::rotate180(&r),
            3 => imageops::rotate270(&r),
            _ => r,
        })
    }
}

pub(crate) fn kilitle<T>(b: &IMFMediaBuffer, f: impl FnOnce(&[u8]) -> T) -> Option<T> {
    unsafe {
        let (mut p, mut n) = (null_mut(), 0);
        b.Lock(&mut p, None, Some(&mut n)).ok()?;
        let c = f(if p.is_null() { &[] } else { std::slice::from_raw_parts(p, n as usize) });
        let _ = b.Unlock();
        Some(c)
    }
}
/// `N` baytlık noktalardan oluşan düzlemi çeyrek turlarla döndürerek ekler.
fn duzlem<const N: usize>(v: &[u8], adim: usize, [en, boy]: [usize; 2], tur: u32, c: &mut Vec<u8>) {
    if tur == 0 {
        for y in 0..boy {
            c.extend_from_slice(&v[y * adim..][..en * N]);
        }
        return;
    }
    let (ge, gb) = if tur % 2 == 1 { (boy, en) } else { (en, boy) };
    let bas = c.len();
    c.resize(bas + ge * gb * N, 0);
    let h = &mut c[bas..];
    // Küçük karelerle gezmek önbelleği boşa harcamaz.
    for ky in (0..gb).step_by(32) {
        for kx in (0..ge).step_by(32) {
            for y in ky..(ky + 32).min(gb) {
                for x in kx..(kx + 32).min(ge) {
                    let (a, b) = match tur {
                        1 => (y, boy - 1 - x),
                        2 => (en - 1 - x, boy - 1 - y),
                        _ => (en - 1 - y, x),
                    };
                    let (s, d) = (b * adim + a * N, (y * ge + x) * N);
                    h[d..d + N].copy_from_slice(&v[s..s + N]);
                }
            }
        }
    }
}
/// Resmi ortalayıp video renklerine çevirir. Boylar çift olmalı.
pub fn nv12_yap(r: &RgbImage, cik: [u32; 2]) -> Vec<u8> {
    let (en, boy) = (cik[0] as usize, cik[1] as usize);
    let (re, rb) = (r.width() as usize, r.height() as usize);
    let (sx, sy) = ((en - re) / 2 & !1, (boy - rb) / 2 & !1);
    let mut c = vec![16u8; en * boy * 3 / 2];
    c[en * boy..].fill(128);
    let hd = boy >= 720;
    let (y, uv) = c.split_at_mut(en * boy);
    let (kr, kg, kb) = if hd { (47, 157, 16) } else { (66, 129, 25) };
    let (ur, ug, vg, vb) = if hd { (26, 86, 102, 10) } else { (38, 74, 94, 18) };
    let v = r.as_raw();
    for j in 0..rb {
        for (o, p) in y[(j + sy) * en + sx..][..re].iter_mut().zip(v[j * re * 3..].chunks_exact(3)) {
            *o = ((kr * p[0] as i32 + kg * p[1] as i32 + kb * p[2] as i32 + 4224) >> 8) as u8;
        }
    }
    for j in 0..rb / 2 {
        for i in 0..re / 2 {
            let k = (j * 2 * re + i * 2) * 3;
            let t = |n: usize| v[k + n] as i32 + v[k + 3 + n] as i32 + v[k + re * 3 + n] as i32 + v[k + re * 3 + 3 + n] as i32;
            let (a, b, d) = (t(0), t(1), t(2));
            let q = (j + sy / 2) * en + sx + i * 2;
            uv[q] = ((112 * d - ur * a - ug * b + 131_584) >> 10).clamp(16, 240) as u8;
            uv[q + 1] = ((112 * a - vg * b - vb * d + 131_584) >> 10).clamp(16, 240) as u8;
        }
    }
    c
}

/// Filmin sesi: istenen hızda, iki kanallı, saniyeye tam oturan akış.
pub struct SesOkur {
    r: IMFSourceReader,
    hiz: f64,
    kanal: usize,
    hedef: f64,
    ara: Vec<[f32; 2]>,
    /// `ara`nın ilk örneğinin zamanı.
    bas: Option<f64>,
    yer: f64,
    bitti: bool,
    kayma: f64,
}
impl SesOkur {
    pub fn ac(yol: &Path, hedef: u32) -> Option<Self> {
        hazirla();
        let r = unsafe {
            let r = MFCreateSourceReaderFromURL(&HSTRING::from(yol), None).ok()?;
            r.SetStreamSelection(0xFFFF_FFFE, false).ok()?;
            r.SetStreamSelection(SES, true).ok()?;
            let t = MFCreateMediaType().ok()?;
            t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio).ok()?;
            t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_Float).ok()?;
            r.SetCurrentMediaType(SES, None, &t).ok()?;
            r
        };
        let mut o = Self { r, hiz: 48000.0, kanal: 2, hedef: hedef as f64, ara: vec![], bas: None, yer: 0.0, bitti: false, kayma: 0.0 };
        o.bicim()?;
        if let Some(g) = gercek_ilk(yol, true) {
            o.git(-1.0);
            o.bitti = o.oku().is_none();
            o.kayma = o.bas.unwrap_or(g) - g;
            o.bas = None;
        }
        Some(o)
    }
    fn bicim(&mut self) -> Option<()> {
        unsafe {
            let t = self.r.GetCurrentMediaType(SES).ok()?;
            self.hiz = t.GetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND).ok()?.max(1) as f64;
            self.kanal = (t.GetUINT32(&MF_MT_AUDIO_NUM_CHANNELS).ok()? as usize).max(1);
        }
        Some(())
    }
    pub fn hiz(&self) -> u32 {
        self.hiz as u32
    }
    pub fn git(&mut self, t: f64) {
        // Art arda gelen parçada akış bozulmaz.
        if (t - self.yer).abs() < 1e-4 && self.bas.is_some() {
            return;
        }
        (self.yer, self.bas, self.bitti) = (t, None, false);
        self.ara.clear();
        let _ = unsafe { self.r.SetCurrentPosition(&GUID::zeroed(), &(((t + self.kayma - 0.1).max(0.0) * 1e7) as i64).into()) };
    }
    fn oku(&mut self) -> Option<()> {
        let (mut bayrak, mut t, mut s) = (0u32, 0i64, None);
        unsafe { self.r.ReadSample(SES, 0, None, Some(&mut bayrak), Some(&mut t), Some(&mut s)).ok()? };
        if bayrak & MF_SOURCE_READERF_CURRENTMEDIATYPECHANGED.0 as u32 != 0 {
            let eski = self.hiz;
            self.bicim()?;
            if eski != self.hiz {
                self.ara.clear();
                self.bas = None;
            }
        }
        if let Some(s) = s {
            let t = t as f64 / 1e7 - self.kayma;
            match self.bas {
                None => self.bas = Some(t),
                // Kaynakta delik varsa sessizlikle dolar.
                Some(b) => {
                    let bosluk = ((t - b) * self.hiz) as i64 - self.ara.len() as i64;
                    if bosluk > self.hiz as i64 / 50 {
                        self.ara.resize(self.ara.len() + bosluk.min(self.hiz as i64 * 60) as usize, [0.0; 2]);
                    }
                }
            }
            let k = self.kanal;
            let ara = &mut self.ara;
            kilitle(&unsafe { s.ConvertToContiguousBuffer().ok()? }, |v| {
                for p in v.chunks_exact(4 * k) {
                    let g = |i: usize| if i < k { f32::from_le_bytes(p[i * 4..][..4].try_into().unwrap()) } else { 0.0 };
                    ara.push(match k {
                        1 => [g(0); 2],
                        2 => [g(0), g(1)],
                        _ => [(g(0) + g(2) * 0.8 + g(4) * 0.5) * 0.7, (g(1) + g(2) * 0.8 + g(5) * 0.5) * 0.7],
                    });
                }
            });
        }
        (bayrak & (MF_SOURCE_READERF_ENDOFSTREAM.0 | MF_SOURCE_READERF_ERROR.0) as u32 == 0).then_some(())
    }
    /// Sıradaki `n` örneği ekler (sol, sağ, sol, sağ…); film biterse sessizlik.
    pub fn al(&mut self, n: usize, c: &mut Vec<i16>) {
        const Y: i64 = 12;
        let son = self.yer + n as f64 / self.hedef;
        while !self.bitti && self.bas.is_none_or(|b| b + (self.ara.len() as i64 - Y - 1) as f64 / self.hiz < son) {
            self.bitti = self.oku().is_none();
        }
        let bas = self.bas.unwrap_or(0.0);
        let al = |i: i64| usize::try_from(i).ok().and_then(|i| self.ara.get(i)).copied().unwrap_or([0.0; 2]);
        let ayni = self.hiz == self.hedef;
        let kes = (self.hedef / self.hiz).min(1.0) as f32;
        let ilk = (self.yer - bas) * self.hiz;
        for i in 0..n {
            let p = ilk + i as f64 * self.hiz / self.hedef;
            let s = if ayni {
                al(p.round() as i64)
            } else {
                let t = p.floor() as i64;
                let k = (p - t as f64) as f32;
                let (mut s, mut w) = ([0f32; 2], 0f32);
                for j in 1 - Y..=Y {
                    let x = j as f32 - k;
                    let a = std::f32::consts::PI * x;
                    let g = if a.abs() < 1e-4 { kes } else { (a * kes).sin() / a } * (0.5 + 0.5 * (a / (Y as f32 + 1.0)).cos());
                    let o = al(t + j);
                    s[0] += o[0] * g;
                    s[1] += o[1] * g;
                    w += g;
                }
                s.map(|s| s / w)
            };
            c.extend(s.map(|x| (x.clamp(-1.0, 1.0) * 32767.0) as i16));
        }
        self.yer = son;
        // Çalınan kısım bırakılır.
        let at = (((son - bas) * self.hiz) as i64 - Y - 2).clamp(0, self.ara.len() as i64) as usize;
        if at > 8192 {
            self.ara.drain(..at);
            self.bas = Some(bas + at as f64 / self.hiz);
        }
    }
}

fn duzen(r: &IMFSourceReader, rgb: bool) -> Result<Duzen> {
    unsafe {
        let t = r.GetCurrentMediaType(GORUNTU)?;
        let b = t.GetUINT64(&MF_MT_FRAME_SIZE)?;
        let (en, satir) = ((b >> 32) as usize, b as u32 as usize);
        let (mut x, mut y, mut gen, mut boy) = (0, 0, en, satir);
        let mut a = [0u8; 16];
        if !rgb && t.GetBlob(&MF_MT_MINIMUM_DISPLAY_APERTURE, &mut a, None).is_ok() {
            let s = |i: usize| i16::from_le_bytes([a[i], a[i + 1]]).max(0) as usize;
            let g = |i: usize| i32::from_le_bytes([a[i], a[i + 1], a[i + 2], a[i + 3]]).max(0) as usize;
            if g(8) > 0 && s(2) + g(8) <= en && g(12) > 0 && s(6) + g(12) <= satir {
                (x, y, gen, boy) = (s(2), s(6), g(8), g(12));
            }
        }
        let don = r.GetNativeMediaType(GORUNTU, 0).and_then(|n| n.GetUINT32(&YON)).unwrap_or(0) / 90 % 4;
        let p = t.GetUINT64(&MF_MT_PIXEL_ASPECT_RATIO).unwrap_or(1 << 32 | 1);
        let par = ((p >> 32) as f64 / (p as u32).max(1) as f64).clamp(0.2, 5.0);
        let adim = t.GetUINT32(&MF_MT_DEFAULT_STRIDE).map_or(0, |a| a as i32);
        let ters = rgb && adim < 0;
        let adim = if adim == 0 { en * if rgb { 4 } else { 1 } } else { adim.unsigned_abs() as usize };
        Ok(Duzen { adim, satir, x, y, en: gen, boy, don, ters, hd: boy >= 720, par })
    }
}
fn rgb_yap(d: &Duzen, rgb: bool, v: &[u8], c: &mut Vec<u8>) -> bool {
    let gerek = if rgb { d.adim * d.satir } else { d.adim * d.satir * 3 / 2 };
    if v.len() < gerek || d.en == 0 || d.boy == 0 {
        return false;
    }
    c.resize(d.en * d.boy * 3, 0);
    let (kr, kgu, kgv, kb) = if d.hd { (459, 55, 136, 541) } else { (409, 100, 208, 516) };
    for (j, s) in c.chunks_exact_mut(d.en * 3).enumerate() {
        let y = j + d.y;
        if rgb {
            let y = if d.ters { d.satir - 1 - y } else { y };
            let q = &v[y * d.adim + d.x * 4..][..d.en * 4];
            for (o, q) in s.chunks_exact_mut(3).zip(q.chunks_exact(4)) {
                (o[0], o[1], o[2]) = (q[2], q[1], q[0]);
            }
            continue;
        }
        let ys = &v[y * d.adim + d.x..][..d.en];
        let uv = &v[d.adim * d.satir + y / 2 * d.adim..];
        for (i, (o, &p)) in s.chunks_exact_mut(3).zip(ys).enumerate() {
            let q = (i + d.x) & !1;
            let p = (p as i32 - 16) * 298 + 128;
            let (u, w) = (uv[q] as i32 - 128, uv[q + 1] as i32 - 128);
            o[0] = ((p + kr * w) >> 8).clamp(0, 255) as u8;
            o[1] = ((p - kgu * u - kgv * w) >> 8).clamp(0, 255) as u8;
            o[2] = ((p + kb * u) >> 8).clamp(0, 255) as u8;
        }
    }
    true
}