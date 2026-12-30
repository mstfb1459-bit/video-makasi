//! Kalıcı kayıt ve arka plan işi: ekran hiç beklemez, dosya yarım kalmaz.

use crate::egui::Context;
use serde::{de::DeserializeOwned, Serialize};
use std::{
    path::{Path, PathBuf},
    sync::{
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
        mpsc::{channel, Receiver, TryRecvError},
        Arc, Mutex,
    },
    time::{Duration, Instant},
};

/// Tek JSON dosyasında duran veri. Değişince kısa süre sonra kendiliğinden kaydedilir.
pub struct Depo<T: Serialize + DeserializeOwned + Default> {
    yol: PathBuf,
    d: T,
    kirli: Option<Instant>,
    /// Son kaydetme hatası; ekranda gösterilir.
    pub hata: Option<String>,
    /// Kayıt bozuk çıktıysa yedekten açıldı bilgisi.
    pub onarildi: bool,
}

/// Önce yeni dosyaya yazar, sonra yerine koyar; elektrik kesilse de eski kayıt sağlam kalır.
pub fn guvenli_yaz(yol: &Path, veri: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(k) = yol.parent() {
        std::fs::create_dir_all(k)?;
    }
    let mut ad = yol.file_name().unwrap_or_default().to_os_string();
    ad.push(".yeni");
    let gecici = yol.with_file_name(ad);
    let mut f = std::fs::File::create(&gecici)?;
    f.write_all(veri)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(gecici, yol)
}

impl<T: Serialize + DeserializeOwned + Default> Depo<T> {
    pub fn ac(yol: PathBuf) -> Self {
        let oku = |y: &Path| std::fs::read(y).ok().and_then(|b| serde_json::from_slice::<T>(&b).ok());
        let yedek = yol.with_extension("yedek");
        let mut onarildi = false;
        let d = match oku(&yol) {
            Some(d) => {
                // Açılıştaki sağlam hâl bir yedekte durur.
                let _ = std::fs::copy(&yol, &yedek);
                d
            }
            None => {
                if yol.exists() {
                    // Bozuk kayıt silinmez, kenara alınır.
                    onarildi = true;
                    let _ = std::fs::rename(&yol, yol.with_extension("bozuk"));
                }
                oku(&yedek).unwrap_or_default()
            }
        };
        Depo { yol, d, kirli: None, hata: None, onarildi }
    }

    /// Değiştirmek için; kayıt kendiliğinden planlanır.
    pub fn yaz(&mut self) -> &mut T {
        self.kirli.get_or_insert_with(Instant::now);
        &mut self.d
    }

    pub fn simdi(&mut self) {
        if self.kirli.take().is_some() {
            let r = serde_json::to_vec(&self.d).map_err(|e| e.to_string());
            self.hata = r.and_then(|b| guvenli_yaz(&self.yol, &b).map_err(|e| e.to_string())).err();
            if self.hata.is_some() {
                self.kirli = Some(Instant::now());
            }
        }
    }

    /// Her karede çağrılır.
    pub fn tik(&mut self, ctx: &Context) {
        if let Some(k) = self.kirli {
            let bekle = Duration::from_millis(if self.hata.is_some() { 5000 } else { 350 });
            if k.elapsed() >= bekle {
                self.simdi();
            } else {
                ctx.request_repaint_after(bekle - k.elapsed());
            }
        }
    }
}
impl<T: Serialize + DeserializeOwned + Default> std::ops::Deref for Depo<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.d
    }
}
impl<T: Serialize + DeserializeOwned + Default> Drop for Depo<T> {
    fn drop(&mut self) {
        self.simdi();
    }
}

/// Arka plan işinin ilerlemesi ve durdurma isteği.
#[derive(Default)]
pub struct Pay {
    pub yapilan: AtomicU64,
    pub toplam: AtomicU64,
    dur: AtomicBool,
    metin: Mutex<String>,
}
impl Pay {
    pub fn oran(&self) -> f32 {
        let t = self.toplam.load(Relaxed);
        if t == 0 { 0.0 } else { (self.yapilan.load(Relaxed) as f32 / t as f32).min(1.0) }
    }
    pub fn dursun(&self) {
        self.dur.store(true, Relaxed);
    }
    pub fn durdu(&self) -> bool {
        self.dur.load(Relaxed)
    }
    pub fn de(&self, m: impl Into<String>) {
        *self.metin.lock().unwrap() = m.into();
    }
    pub fn metin(&self) -> String {
        self.metin.lock().unwrap().clone()
    }
    pub fn toplam(&self, n: u64) {
        self.toplam.store(n, Relaxed);
    }
    pub fn ekle(&self, n: u64) {
        self.yapilan.fetch_add(n, Relaxed);
    }
}

/// Ayrı iş parçacığında çalışan ve sonucunu bir kez veren iş.
pub struct Is<T> {
    al: Receiver<T>,
    pub pay: Arc<Pay>,
}
impl<T: Send + 'static> Is<T> {
    pub fn basla(ctx: &Context, f: impl FnOnce(&Pay) -> T + Send + 'static) -> Is<T> {
        let (ver, al) = channel();
        let pay = Arc::new(Pay::default());
        let (p, c) = (pay.clone(), ctx.clone());
        std::thread::spawn(move || {
            let _ = ver.send(f(&p));
            c.request_repaint();
        });
        Is { al, pay }
    }
}

/// İş bittiyse sonucu verir ve yuvayı boşaltır; sürüyorsa ekranı ara ara tazeler.
pub fn bitti<T>(is: &mut Option<Is<T>>, ctx: &Context) -> Option<T> {
    match is.as_ref()?.al.try_recv() {
        Ok(t) => {
            *is = None;
            Some(t)
        }
        Err(TryRecvError::Empty) => {
            ctx.request_repaint_after(Duration::from_millis(60));
            None
        }
        Err(TryRecvError::Disconnected) => {
            *is = None;
            None
        }
    }
}
