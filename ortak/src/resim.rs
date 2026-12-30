//! Resim okuma (telefonun yön bilgisiyle) ve arka planda hazırlanan küçük resimler.

use crate::egui::{ColorImage, Context, TextureHandle, TextureOptions};
use image::{imageops::FilterType, DynamicImage, ImageDecoder, ImageReader};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        mpsc::{channel, Receiver, Sender},
        Arc, Mutex,
    },
};

pub const UZANTILAR: &[&str] = &["jpg", "jpeg", "png", "bmp", "gif", "webp", "tif", "tiff"];
pub const SUZGEC: &str = "*.jpg;*.jpeg;*.png;*.bmp;*.gif;*.webp;*.tif;*.tiff";

/// Resmi açar ve doğru yöne çevirir.
pub fn oku(yol: &Path) -> Result<DynamicImage, String> {
    let f = || -> image::ImageResult<DynamicImage> {
        let mut d = ImageReader::open(yol)?.with_guessed_format()?.into_decoder()?;
        let yon = d.orientation().unwrap_or(image::metadata::Orientation::NoTransforms);
        let mut r = DynamicImage::from_decoder(d)?;
        r.apply_orientation(yon);
        Ok(r)
    };
    f().map_err(|e| e.to_string())
}

/// En uzun kenarı `boy` olacak şekilde küçültür; küçükse dokunmaz.
pub fn sigdir(r: &DynamicImage, boy: u32) -> DynamicImage {
    if r.width().max(r.height()) <= boy { r.clone() } else { r.resize(boy, boy, if boy <= 700 { FilterType::Triangle } else { FilterType::CatmullRom }) }
}
pub fn doku(ctx: &Context, ad: &str, r: &DynamicImage) -> TextureHandle {
    ctx.load_texture(ad, renkli(r), TextureOptions::LINEAR)
}
pub fn renkli(r: &DynamicImage) -> ColorImage {
    let r = r.to_rgba8();
    ColorImage::from_rgba_unmultiplied([r.width() as usize, r.height() as usize], &r)
}

pub enum Durum {
    Bekliyor,
    Olmadi,
    Hazir(TextureHandle),
}
type Is = (PathBuf, u32);
type Biten = (PathBuf, Option<ColorImage>, (u32, u32));

/// Küçük resim deposu. Ekranda istenen resimler iki iş parçacığında açılır; en eski kullanılan atılır.
pub struct Kucukler {
    harita: HashMap<PathBuf, (Durum, (u32, u32), u64)>,
    gonder: Sender<Is>,
    al: Receiver<Biten>,
    sayac: u64,
    en_cok: usize,
}
impl Kucukler {
    pub fn yeni(ctx: &Context, en_cok: usize) -> Self {
        let (gonder, is) = channel::<Is>();
        let (ver, al) = channel();
        let is = Arc::new(Mutex::new(is));
        for _ in 0..2 {
            let (is, ver, ctx) = (is.clone(), ver.clone(), ctx.clone());
            std::thread::spawn(move || loop {
                let g = match is.lock() {
                    Ok(k) => k.recv(),
                    Err(_) => return,
                };
                let Ok((yol, boy)) = g else { return };
                let y = yol.clone();
                // Bozuk bir dosya yalnız kendi resmini kaybettirir.
                let r = std::panic::catch_unwind(move || oku(&y).ok().map(|r| ((r.width(), r.height()), renkli(&sigdir(&r, boy))))).ok().flatten();
                let (b, r) = r.map_or(((0, 0), None), |r| (r.0, Some(r.1)));
                if ver.send((yol, r, b)).is_err() {
                    return;
                }
                ctx.request_repaint();
            });
        }
        Kucukler { harita: HashMap::new(), gonder, al, sayac: 0, en_cok }
    }
    pub fn al(&mut self, ctx: &Context, yol: &Path, boy: u32) -> &Durum {
        while let Ok((y, r, b)) = self.al.try_recv() {
            let d = r.map_or(Durum::Olmadi, |r| Durum::Hazir(ctx.load_texture(y.to_string_lossy(), r, TextureOptions::LINEAR)));
            if let Some(h) = self.harita.get_mut(&y) {
                (h.0, h.1) = (d, b);
            }
        }
        self.sayac += 1;
        if !self.harita.contains_key(yol) {
            if self.harita.len() >= self.en_cok {
                if let Some(e) = self.harita.iter().filter(|h| !matches!(h.1 .0, Durum::Bekliyor)).min_by_key(|h| h.1 .2).map(|h| h.0.clone()) {
                    self.harita.remove(&e);
                }
            }
            let _ = self.gonder.send((yol.to_path_buf(), boy));
        }
        let h = self.harita.entry(yol.to_path_buf()).or_insert((Durum::Bekliyor, (0, 0), 0));
        h.2 = self.sayac;
        &h.0
    }
    /// Asıl resmin boyutu; okunmadıysa (0, 0).
    pub fn olcu(&self, yol: &Path) -> (u32, u32) {
        self.harita.get(yol).map_or((0, 0), |h| h.1)
    }
    pub fn unut(&mut self, yol: &Path) {
        self.harita.remove(yol);
    }
}

/// Resmi kutuya oranını bozmadan yerleştirir; `doldur` ise taşan kenarı keser.
pub fn ciz(p: &crate::egui::Painter, kutu: crate::egui::Rect, t: &TextureHandle, doldur: bool, yuvarlak: f32) -> crate::egui::Rect {
    use crate::egui::{pos2, Color32, Rect};
    let b = t.size_vec2();
    let (ox, oy) = (kutu.width() / b.x, kutu.height() / b.y);
    let (k, uv) = if doldur {
        let o = ox.max(oy);
        let (u, v) = (kutu.width() / (b.x * o) / 2.0, kutu.height() / (b.y * o) / 2.0);
        (kutu, Rect::from_min_max(pos2(0.5 - u, 0.5 - v), pos2(0.5 + u, 0.5 + v)))
    } else {
        (Rect::from_center_size(kutu.center(), b * ox.min(oy)), Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0)))
    };
    let mut s = crate::egui::epaint::RectShape::filled(k, yuvarlak, Color32::WHITE);
    s.fill_texture_id = t.id();
    s.uv = uv;
    p.add(s);
    k
}
