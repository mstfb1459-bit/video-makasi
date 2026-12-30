//! Şeritteki küçük resimler ve ses dalgası, arka planda.

use corseus_ortak::{
    egui::Context,
    film::{KareOkur, SesOkur},
    image::RgbImage,
};
use std::{
    collections::{HashMap, HashSet},
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Condvar, Mutex,
    },
    time::Instant,
};

pub const BOY: u32 = 64;
/// Film, düzey, sıra: an = sıra × 0,05 × 2^düzey.
pub type Yer = (usize, i32, i64);
pub fn duzey_adim(d: i32) -> f64 {
    0.05 * 2f64.powi(d)
}
#[derive(Default)]
struct Hal {
    istek: Mutex<Vec<Yer>>,
    dosya: Mutex<Vec<PathBuf>>,
    zil: Condvar,
    hazir: Mutex<Vec<(Yer, RgbImage)>>,
    kapan: AtomicBool,
}
pub struct Kucuk(Arc<Hal>);
impl Drop for Kucuk {
    fn drop(&mut self) {
        self.0.kapan.store(true, Relaxed);
        drop(self.0.istek.lock());
        self.0.zil.notify_all();
    }
}
impl Kucuk {
    pub fn yeni(ctx: &Context) -> Self {
        let h = Arc::new(Hal::default());
        let (a, c) = (h.clone(), ctx.clone());
        std::thread::spawn(move || calis(&a, &c));
        Self(h)
    }
    pub fn dosyalar(&self, d: Vec<PathBuf>) {
        *self.0.dosya.lock().unwrap() = d;
    }
    /// Ekranda eksik olanlar, istenen sırayla.
    pub fn iste(&self, l: Vec<Yer>) {
        let mut i = self.0.istek.lock().unwrap();
        if *i != l {
            *i = l;
            self.0.zil.notify_one();
        }
    }
    pub fn al(&self) -> Vec<(Yer, RgbImage)> {
        std::mem::take(&mut *self.0.hazir.lock().unwrap())
    }
}
fn calis(h: &Hal, ctx: &Context) {
    let mut acik: HashMap<usize, Option<KareOkur>> = HashMap::new();
    let mut biten: HashSet<Yer> = HashSet::new();
    let mut boya = Instant::now();
    loop {
        let y = {
            let mut i = h.istek.lock().unwrap();
            loop {
                if h.kapan.load(Relaxed) {
                    return;
                }
                // Yeniden istenen, ekranda unutulmuş demektir.
                biten.retain(|b| i.contains(b));
                if let Some(y) = i.iter().find(|y| !biten.contains(y)) {
                    break *y;
                }
                ctx.request_repaint();
                i = h.zil.wait(i).unwrap();
            }
        };
        biten.insert(y);
        if !acik.contains_key(&y.0) && acik.len() >= 3 {
            acik.clear();
        }
        let k = acik.entry(y.0).or_insert_with(|| KareOkur::ac(h.dosya.lock().unwrap().get(y.0)?));
        let Some(k) = k else { continue };
        let b = k.bilgi;
        let o = (BOY as f64 / b.boy as f64).min(1.0);
        let boy = [((b.en as f64 * o).round() as u32).max(2), ((b.boy as f64 * o).round() as u32).max(2)];
        if !k.kare_en_cok(y.2 as f64 * duzey_adim(y.1), 40) {
            continue;
        }
        if let Some(r) = k.resim([0.0, 0.0, 1.0, 1.0], boy) {
            h.hazir.lock().unwrap().push((y, r));
            if boya.elapsed().as_millis() > 60 {
                boya = Instant::now();
                ctx.request_repaint();
            }
        }
    }
}

/// 10 ms'lik tepeler ve 64'lük özeti.
#[derive(Default)]
pub struct Dalga {
    ince: Vec<u8>,
    kaba: Vec<u8>,
}
impl Dalga {
    /// Aralıktaki en yüksek ses, 0–1.
    pub fn tepe(&self, a: f64, b: f64) -> f32 {
        let (l, k) = if b - a > 1.3 { (&self.kaba, 100.0 / 64.0) } else { (&self.ince, 100.0) };
        let i = (a * k).max(0.0) as usize;
        let j = ((b * k).ceil().max(0.0) as usize).clamp(i + 1, i + 5000).min(l.len());
        l.get(i..j).and_then(|l| l.iter().max()).map_or(0.0, |x| *x as f32 / 255.0)
    }
}
pub fn dalga(yol: PathBuf, sure: f64, dur: Arc<AtomicBool>, ctx: &Context) -> Arc<Mutex<Dalga>> {
    let d = Arc::new(Mutex::new(Dalga::default()));
    let (a, ctx) = (d.clone(), ctx.clone());
    std::thread::spawn(move || {
        let Some(k) = SesOkur::ac(&yol, 48000) else { return };
        let hiz = k.hiz();
        let Some(mut k) = (if hiz == 48000 { Some(k) } else { SesOkur::ac(&yol, hiz) }) else { return };
        k.git(0.0);
        let n = hiz as usize / 100;
        let mut v = Vec::new();
        let mut boya = Instant::now();
        // Her turda 0,64 saniye.
        for _ in 0..(sure / 0.64).ceil() as usize {
            if dur.load(Relaxed) {
                return;
            }
            v.clear();
            k.al(n * 64, &mut v);
            let t: Vec<u8> = v.chunks(n * 2).map(|p| ((p.iter().map(|x| x.unsigned_abs()).max().unwrap_or(0) as f32 / 32768.0).min(1.0).sqrt() * 255.0) as u8).collect();
            let mut d = a.lock().unwrap();
            d.kaba.push(t.iter().copied().max().unwrap_or(0));
            d.ince.extend(t);
            drop(d);
            if boya.elapsed().as_millis() > 300 {
                boya = Instant::now();
                ctx.request_repaint();
            }
        }
        ctx.request_repaint();
    });
    d
}