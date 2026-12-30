//! Oynatıcı: kalan parçaları arada boşluk bırakmadan, tek filmmiş gibi çalar.
//! Saat sestedir; görüntü ona uyar.

use corseus_ortak::{
    egui::{ColorImage, Context, TextureHandle, TextureOptions},
    film::{KareOkur, SesOkur},
};
use std::{
    collections::{HashSet, VecDeque},
    path::PathBuf,
    ptr::null_mut,
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        Arc, Condvar, Mutex,
    },
    time::{Duration, Instant},
};
use windows_sys::Win32::Media::{Audio::*, MMTIME, MMTIME_0, TIME_BYTES};

const HIZ: u32 = 48000;
const KUYRUK: usize = 14;
/// Film sırası, başı ve sonu.
pub type Aralik = (usize, f64, f64);

#[derive(Clone, Default)]
struct Emir {
    nesil: u64,
    dosya: Arc<Vec<PathBuf>>,
    liste: Arc<Vec<Aralik>>,
    /// Çıkacak videonun saatiyle.
    bas: f64,
    oynuyor: bool,
    durgun: Option<(usize, f64)>,
    kapan: bool,
}
struct Kare {
    nesil: u64,
    t: f64,
    boy: [usize; 2],
    rgb: Vec<u8>,
}
#[derive(Default)]
struct Ortak {
    emir: Mutex<Emir>,
    zil: Condvar,
    saat: Mutex<Option<(u64, f64, Instant)>>,
    kuyruk: Mutex<VecDeque<Kare>>,
    yer: Condvar,
    durgun: Mutex<Option<Kare>>,
    /// Görüntüsü bu emir için hazır.
    hazir: AtomicU64,
    sessiz: AtomicBool,
    yok: Mutex<HashSet<usize>>,
}
impl Ortak {
    fn bekle(&self, son: u64) -> Emir {
        let mut e = self.emir.lock().unwrap();
        while e.nesil == son && !e.kapan {
            e = self.zil.wait(e).unwrap();
        }
        e.clone()
    }
    fn degisti(&self, n: u64) -> bool {
        let e = self.emir.lock().unwrap();
        e.nesil != n || e.kapan
    }
    /// Yeni emir gelirse erken döner.
    fn uyu(&self, n: u64, ms: u64) -> bool {
        let e = self.emir.lock().unwrap();
        if e.nesil != n || e.kapan {
            return false;
        }
        let e = self.zil.wait_timeout(e, Duration::from_millis(ms)).unwrap().0;
        e.nesil == n && !e.kapan
    }
    fn simdi(&self, n: u64) -> Option<f64> {
        self.saat.lock().unwrap().filter(|s| s.0 == n).map(|s| s.1 + s.2.elapsed().as_secs_f64())
    }
}

pub struct Oynat {
    o: Arc<Ortak>,
    doku: Option<TextureHandle>,
}
impl Drop for Oynat {
    fn drop(&mut self) {
        self.emir(|e| e.kapan = true);
        self.o.yer.notify_all();
    }
}
impl Oynat {
    pub fn yeni(ctx: &Context) -> Self {
        let o = Arc::new(Ortak::default());
        let (a, c) = (o.clone(), ctx.clone());
        std::thread::spawn(move || ses_dongusu(&a, &c));
        let (a, c) = (o.clone(), ctx.clone());
        std::thread::spawn(move || goruntu_dongusu(&a, &c));
        Self { o, doku: None }
    }
    fn emir(&self, f: impl FnOnce(&mut Emir)) {
        let mut e = self.o.emir.lock().unwrap();
        e.nesil += 1;
        f(&mut e);
        drop(e);
        self.o.zil.notify_all();
        self.o.yer.notify_all();
    }
    pub fn dosyalar(&self, d: Vec<PathBuf>) {
        self.o.emir.lock().unwrap().dosya = Arc::new(d);
    }
    pub fn oynat(&self, liste: Vec<Aralik>, bas: f64) {
        self.emir(|e| (e.liste, e.bas, e.oynuyor, e.durgun) = (Arc::new(liste), bas, true, None));
    }
    /// Durur ve filmin o anını gösterir.
    pub fn dur(&self, film: usize, t: f64) {
        self.emir(|e| (e.oynuyor, e.durgun) = (false, Some((film, t))));
    }
    /// Çalarken çıkacak videonun saati.
    pub fn yer(&self) -> Option<f64> {
        let e = self.o.emir.lock().unwrap();
        let (n, b) = (e.nesil, e.bas);
        let o = e.oynuyor;
        drop(e);
        o.then(|| self.o.simdi(n).unwrap_or(b).max(b))
    }
    pub fn sessiz(&self, s: bool) {
        self.o.sessiz.store(s, Relaxed);
    }
    /// Bu filmin görüntüsünü Windows açamıyor.
    pub fn goruntu_yok(&self, film: usize) -> bool {
        self.o.yok.lock().unwrap().contains(&film)
    }
    /// Şimdi ekranda durması gereken kare.
    pub fn resim(&mut self, ctx: &Context) -> Option<TextureHandle> {
        let (n, oynuyor) = {
            let e = self.o.emir.lock().unwrap();
            (e.nesil, e.oynuyor)
        };
        let mut yeni = self.o.durgun.lock().unwrap().take();
        if oynuyor {
            let t = self.yer().unwrap_or(0.0);
            let mut k = self.o.kuyruk.lock().unwrap();
            while k.front().is_some_and(|x| x.nesil != n || x.t <= t + 0.008) {
                yeni = k.pop_front().filter(|x| x.nesil == n).or(yeni);
            }
            let sonra = k.front().map_or(0.015, |x| (x.t - t).clamp(0.004, 0.05));
            drop(k);
            self.o.yer.notify_all();
            ctx.request_repaint_after(Duration::from_secs_f64(sonra));
        }
        if let Some(k) = yeni {
            let r = ColorImage::from_rgb(k.boy, &k.rgb);
            match &mut self.doku {
                Some(d) => d.set(r, TextureOptions::LINEAR),
                None => self.doku = Some(ctx.load_texture("film", r, TextureOptions::LINEAR)),
            }
        }
        self.doku.clone()
    }
}

/// Emre en yakın `n` filmin okuyucusu açık kalır.
fn okuyucu<'a, T>(l: &'a mut Vec<(usize, Option<T>)>, film: usize, ac: impl FnOnce() -> Option<T>) -> Option<&'a mut T> {
    let i = l.iter().position(|x| x.0 == film);
    let x = match i {
        Some(i) => l.remove(i),
        None => (film, ac()),
    };
    if l.len() >= 3 {
        l.remove(0);
    }
    l.push(x);
    l.last_mut()?.1.as_mut()
}

fn goruntu_dongusu(o: &Ortak, ctx: &Context) {
    let mut acik: Vec<(usize, Option<KareOkur>)> = vec![];
    let mut son = 0;
    let mut cizim = Instant::now();
    loop {
        let e = o.bekle(son);
        if e.kapan {
            return;
        }
        son = e.nesil;
        if e.oynuyor {
            oynat(o, &e, &mut acik);
            o.hazir.store(son, Relaxed);
            continue;
        }
        let Some((f, t)) = e.durgun else { continue };
        let Some(k) = ac(o, &e, &mut acik, f) else {
            ctx.request_repaint();
            continue;
        };
        k.ara(t);
        loop {
            let vardi = k.sur(t, 8);
            let yeni = o.degisti(son);
            // Hızlı sürüklerken yakın kareler de görünür.
            if vardi || yeni && cizim.elapsed().as_millis() > 120 {
                if k.zaman() < 0.0 {
                    k.kare(t);
                }
                if let Some(x) = cek(k, son, 0.0) {
                    *o.durgun.lock().unwrap() = Some(x);
                    ctx.request_repaint();
                }
                cizim = Instant::now();
                break;
            }
            if yeni {
                break;
            }
        }
    }
}
fn ac<'a>(o: &Ortak, e: &Emir, l: &'a mut Vec<(usize, Option<KareOkur>)>, f: usize) -> Option<&'a mut KareOkur> {
    let k = okuyucu(l, f, || KareOkur::ac(e.dosya.get(f)?));
    if k.is_none() {
        o.yok.lock().unwrap().insert(f);
    }
    k
}
fn cek(k: &KareOkur, nesil: u64, t: f64) -> Option<Kare> {
    let b = &k.bilgi;
    let o = (960.0 / b.en as f64).min(540.0 / b.boy as f64).min(1.0);
    let boy = [b.en, b.boy].map(|x| ((x as f64 * o).round() as usize).max(2));
    Some(Kare { nesil, t, boy, rgb: k.onizle(boy)? })
}
fn oynat(o: &Ortak, e: &Emir, acik: &mut Vec<(usize, Option<KareOkur>)>) -> Option<()> {
    let n = e.nesil;
    let mut top = 0.0;
    let mut konan = Instant::now();
    for &(f, b, s) in e.liste.iter() {
        let once = top;
        top += s - b;
        if top <= e.bas + 0.0005 {
            continue;
        }
        let ilk = b + (e.bas - once).max(0.0);
        let Some(k) = ac(o, e, acik, f) else { continue };
        let adim = 1.0 / k.bilgi.fps.min(60.0);
        let (mut t, mut sonz) = (ilk, f64::MIN);
        k.ara(t);
        while t < s - 0.001 {
            while !k.sur(t, 8) {
                if o.degisti(n) {
                    return None;
                }
            }
            if o.degisti(n) {
                return None;
            }
            let z = k.zaman();
            if z != sonz {
                sonz = z;
                let an = once + z.max(ilk) - b;
                // Geride kalınca kare atlanır ama ekran donmaz.
                let gec = o.simdi(n).is_some_and(|s| s > an + 0.1) && konan.elapsed().as_millis() < 250;
                if !gec {
                    if let Some(x) = cek(k, n, an) {
                        let mut q = o.kuyruk.lock().unwrap();
                        q.retain(|x| x.nesil == n);
                        while q.len() >= KUYRUK {
                            q = o.yer.wait_timeout(q, Duration::from_millis(40)).unwrap().0;
                            if o.degisti(n) {
                                return None;
                            }
                        }
                        q.push_back(x);
                        konan = Instant::now();
                    }
                    o.hazir.store(n, Relaxed);
                }
            }
            t = (z + adim).max(t + adim * 0.5);
        }
    }
    Some(())
}

fn ses_dongusu(o: &Ortak, ctx: &Context) {
    let mut acik: Vec<(usize, Option<SesOkur>)> = vec![];
    let mut son = 0;
    loop {
        let e = o.bekle(son);
        if e.kapan {
            return;
        }
        son = e.nesil;
        if !e.oynuyor {
            continue;
        }
        // Ses ilk kareyi bekler, ikisi birlikte başlar.
        let z = Instant::now();
        while o.hazir.load(Relaxed) != son && z.elapsed().as_millis() < 2000 {
            if !o.uyu(son, 4) {
                break;
            }
        }
        if o.degisti(son) {
            continue;
        }
        let sure: f64 = e.liste.iter().map(|l| l.2 - l.1).sum();
        let saat = |t: f64| *o.saat.lock().unwrap() = Some((son, t, Instant::now()));
        if cal(o, &e, &mut acik, &saat).is_none() {
            // Ses aygıtı yoksa saat kendi yürür.
            saat(e.bas);
            while o.uyu(son, 20) && o.simdi(son).is_some_and(|t| t < sure) {}
        }
        let mut g = o.emir.lock().unwrap();
        if g.nesil == son {
            g.oynuyor = false;
            g.bas = sure;
            g.durgun = e.liste.last().map(|l| (l.0, (l.2 - 0.02).max(l.1)));
            g.nesil += 1;
            drop(g);
            o.zil.notify_all();
            ctx.request_repaint();
        }
    }
}
/// Aygıt açılamadıysa `None`.
fn cal(o: &Ortak, e: &Emir, acik: &mut Vec<(usize, Option<SesOkur>)>, saat: &dyn Fn(f64)) -> Option<()> {
    let n = e.nesil;
    let mut c = Cikis::ac(HIZ)?;
    let mut yollanan = 0u32;
    // Parça sınırları tek saatten yuvarlanır; birikme olmaz.
    let ornek = |t: f64| (t * HIZ as f64).round() as i64;
    let bas = ornek(e.bas);
    let saatle = |c: &Cikis| {
        let k = c.calinan();
        if k > 0 {
            let t = e.bas + k as f64 / HIZ as f64;
            if o.simdi(n).is_none_or(|s| (s - t).abs() > 0.03) {
                saat(t);
            }
        }
        k
    };
    let mut top = 0.0;
    for &(f, b, s) in e.liste.iter() {
        let once = top;
        top += s - b;
        let mut yer = ornek(once).max(bas);
        let bit = ornek(top);
        if bit <= yer {
            continue;
        }
        let mut k = okuyucu(acik, f, || SesOkur::ac(e.dosya.get(f)?, HIZ));
        if let Some(k) = &mut k {
            k.git(b + yer as f64 / HIZ as f64 - once);
        }
        while yer < bit {
            while yollanan.saturating_sub(saatle(&c)) > HIZ * 2 / 5 {
                if !o.uyu(n, 15) {
                    return Some(());
                }
            }
            if o.degisti(n) {
                return Some(());
            }
            let m = (bit - yer).min(HIZ as i64 / 20) as usize;
            let mut v = Vec::with_capacity(m * 2);
            match &mut k {
                Some(k) => k.al(m, &mut v),
                None => v.resize(m * 2, 0),
            }
            if o.sessiz.load(Relaxed) {
                v.fill(0);
            }
            c.yolla(v);
            yollanan += m as u32;
            yer += m as i64;
        }
    }
    let z = Instant::now();
    let kalan = yollanan.saturating_sub(c.calinan()) as f64 / HIZ as f64 + 0.5;
    while saatle(&c) < yollanan && z.elapsed().as_secs_f64() < kalan {
        if !o.uyu(n, 10) {
            break;
        }
    }
    Some(())
}
struct Cikis {
    h: HWAVEOUT,
    b: Vec<(Box<WAVEHDR>, Vec<i16>)>,
}
impl Cikis {
    fn ac(hiz: u32) -> Option<Self> {
        let f = WAVEFORMATEX { wFormatTag: 1, nChannels: 2, nSamplesPerSec: hiz, nAvgBytesPerSec: hiz * 4, nBlockAlign: 4, wBitsPerSample: 16, cbSize: 0 };
        let mut h = null_mut();
        (unsafe { waveOutOpen(&mut h, WAVE_MAPPER, &f, 0, 0, 0) } == 0).then_some(Self { h, b: vec![] })
    }
    fn yolla(&mut self, mut v: Vec<i16>) {
        const N: u32 = std::mem::size_of::<WAVEHDR>() as u32;
        unsafe {
            let h = self.h;
            self.b.retain_mut(|(b, _)| {
                let bitti = b.dwFlags & WHDR_DONE != 0;
                if bitti {
                    waveOutUnprepareHeader(h, &mut **b, N);
                }
                !bitti
            });
            let mut b: Box<WAVEHDR> = Box::new(std::mem::zeroed());
            b.lpData = v.as_mut_ptr() as *mut u8;
            b.dwBufferLength = v.len() as u32 * 2;
            if waveOutPrepareHeader(h, &mut *b, N) == 0 {
                waveOutWrite(h, &mut *b, N);
                self.b.push((b, v));
            }
        }
    }
    fn calinan(&self) -> u32 {
        let mut t = MMTIME { wType: TIME_BYTES, u: MMTIME_0 { cb: 0 } };
        unsafe {
            waveOutGetPosition(self.h, &mut t, std::mem::size_of::<MMTIME>() as u32);
            if t.wType == TIME_BYTES { t.u.cb / 4 } else { t.u.sample }
        }
    }
}
impl Drop for Cikis {
    fn drop(&mut self) {
        unsafe {
            waveOutReset(self.h);
            for (b, _) in &mut self.b {
                waveOutUnprepareHeader(self.h, &mut **b, std::mem::size_of::<WAVEHDR>() as u32);
            }
            waveOutClose(self.h);
        }
    }
}
