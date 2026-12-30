#![windows_subsystem = "windows"]
//! Video Makası: videoyu kaliteyi bozmadan keser, böler, birleştirir.

mod isle;
mod kucuk;
mod oynat;

use corseus_ortak::{
    depo::{self, Depo, Is},
    dil::iki,
    dosya::{self, Neyi},
    egui::{self, pos2, vec2, Align2, Color32, CursorIcon, Id, Key, Modifiers, Rect, Rounding, Sense, Shape, Stroke, TextureHandle, Ui, UiBuilder, WidgetInfo, WidgetType},
    film, ikif,
    image::RgbImage,
    kabuk::{self, sayi, Bilgi, Kabuk, Uygulama},
    tema::{self, kalin, simge_yazi, yazi as harf, Tur},
    ton,
};
use isle::{Biten, Cikti, Film, Parca, Plan, Siparis};
use kucuk::{duzey_adim, Dalga, Kucuk, Yer};
use oynat::Oynat;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        Arc, Mutex,
    },
    time::Instant,
};

static BILGI: Bilgi = Bilgi {
    kimlik: "VideoMakasi",
    ad: ("Video Makası", "Video Cutter"),
    surum: env!("CARGO_PKG_VERSION"),
    simge: include_bytes!(concat!(env!("OUT_DIR"), "/simge64.rgba")),
    takim: [0x132220, 0x0E1A18, 0x1D302D, 0x28413D, 0x34524D, 0xEFFAF7, 0x9DB8B2, 0x34C9A3, 0x63DDBE, 0xA8F0DD, 0x0A1412],
    boy: [1000.0, 670.0],
    en_az: [940.0, 560.0],
    tepsili: false,
    yazilar: &[],
};
const EN_KISA: f64 = 0.1;

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(default)]
struct Secim {
    /// 0 kayıpsız, 1 tam yerinden.
    kip: usize,
    cikti: usize,
}
impl Secim {
    fn cikti(&self) -> Cikti {
        [Cikti::Tek, Cikti::Ayri, Cikti::Ses][self.cikti.min(2)]
    }
}
/// Geri alınabilen kısım.
#[derive(Clone, PartialEq, Default)]
struct Belge {
    l: Vec<Parca>,
    don: u32,
    sessiz: bool,
}
#[derive(Clone)]
enum Tut {
    Cetvel,
    /// Parçanın sol ya da sağ kenarı; çekiş başındaki parçalar.
    Kenar { i: usize, sol: bool, ortak: bool, x0: f32, once: Vec<Parca> },
    Tasi { i: usize, x0: f32, basladi: bool },
}
struct Program {
    d: Depo<Secim>,
    film: Vec<Film>,
    dalga: Vec<Arc<Mutex<Dalga>>>,
    b: Belge,
    geri: Vec<Belge>,
    ileri: Vec<Belge>,
    son_neden: (&'static str, Instant),
    /// Oynatma çizgisi: hangi parça, filmin hangi anı.
    ima: (usize, f64),
    gor: [f64; 2],
    tam: bool,
    tut: Option<Tut>,
    oynat: Oynat,
    caliyordu: bool,
    kucuk: Kucuk,
    resim: HashMap<Yer, TextureHandle>,
    dur: Arc<AtomicBool>,
    sec: Option<Is<Vec<PathBuf>>>,
    yukle: Option<Is<Vec<(PathBuf, Option<Film>)>>>,
    yer: Option<Is<Option<PathBuf>>>,
    uret: Option<(Is<Result<Biten, String>>, Instant)>,
    biten: Option<Biten>,
    kaydedildi: bool,
}

fn main() {
    kabuk::calistir(&BILGI, |k| {
        let mut p = Program {
            d: Depo::ac(k.veri.join("secim.json")),
            film: vec![],
            dalga: vec![],
            b: Belge::default(),
            geri: vec![],
            ileri: vec![],
            son_neden: ("", Instant::now()),
            ima: (0, 0.0),
            gor: [0.0, 1.0],
            tam: true,
            tut: None,
            oynat: Oynat::yeni(&k.ctx),
            caliyordu: false,
            kucuk: Kucuk::yeni(&k.ctx),
            resim: HashMap::new(),
            dur: Default::default(),
            sec: None,
            yukle: None,
            yer: None,
            uret: None,
            biten: None,
            kaydedildi: true,
        };
        let l: Vec<_> = std::env::args_os().skip(1).map(PathBuf::from).filter(|y| y.is_file()).collect();
        p.yukle(l, k);
        p
    });
}

fn ad_ver(c: &egui::Response, ad: impl ToString) {
    let ad = ad.to_string();
    c.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, &ad));
}
fn perde<R>(ctx: &egui::Context, id: &str, en: f32, ic: impl FnOnce(&mut Ui) -> R) -> R {
    let e = ctx.screen_rect();
    egui::Area::new(Id::new((id, "arka"))).order(egui::Order::Middle).fixed_pos(e.min).show(ctx, |ui| {
        ui.allocate_rect(e, Sense::click_and_drag());
        ui.painter().rect_filled(e, 0.0, Color32::from_black_alpha(130));
    });
    egui::Area::new(Id::new(id))
        .order(egui::Order::Foreground)
        .anchor(Align2::CENTER_CENTER, [0.0, 0.0])
        .show(ctx, |ui| {
            egui::Frame::none().fill(ton::kart()).rounding(14.0).inner_margin(22.0).stroke(Stroke::new(1.0_f32, ton::kenar())).show(ui, |ui| {
                ui.set_width(en);
                ic(ui)
            })
            .inner
        })
        .inner
}
fn boyut(b: u64) -> String {
    if b >= 1 << 20 { format!("{} MB", sayi(b as f64 / 1048576.0, 1)) } else { format!("{} KB", (b / 1024).max(1)) }
}
fn saat(t: f64) -> String {
    let s = t.max(0.0) as u64;
    if s >= 3600 { format!("{}:{:02}:{:02}", s / 3600, s / 60 % 60, s % 60) } else { format!("{:02}:{:02}", s / 60, s % 60) }
}
fn doku(ctx: &egui::Context, ad: &str, r: &RgbImage) -> TextureHandle {
    ctx.load_texture(ad, egui::ColorImage::from_rgb([r.width() as usize, r.height() as usize], r), egui::TextureOptions::LINEAR)
}
/// Altında seçenek listesi açılan düğme; seçilenin sırasını verir.
fn acilir(ui: &mut Ui, ad: &str, simdi: &str, l: &[String], secili: usize) -> Option<usize> {
    let g = ui.painter().layout_no_wrap(ad.into(), harf(12.0), ton::sonuk());
    let s = ui.painter().layout_no_wrap(simdi.into(), kalin(14.0), ton::yazi());
    let en = g.size().x.max(s.size().x + 18.0) + 22.0;
    let (q, r) = ui.allocate_exact_size(vec2(en, 44.0), Sense::click());
    ad_ver(&r, ad);
    let id = r.id.with("liste");
    let acik = ui.memory(|m| m.is_popup_open(id));
    let h = ui.ctx().animate_bool_with_time(r.id.with("h"), r.hovered() || acik, 0.12);
    let p = ui.painter();
    p.rect(q, 10.0, tema::ara(ton::kart(), ton::kart2(), h), Stroke::new(1.0_f32, tema::ara(ton::kenar(), ton::acik(), if acik { 1.0 } else { h * 0.4 })));
    p.galley(q.min + vec2(11.0, 5.0), g, ton::sonuk());
    let y = q.top() + 21.0;
    p.text(pos2(q.left() + 11.0 + s.size().x + 7.0, y + 10.0), Align2::LEFT_CENTER, "\u{E70D}", simge_yazi(8.5), ton::sonuk());
    p.galley(pos2(q.left() + 11.0, y), s, ton::yazi());
    let r = r.on_hover_cursor(CursorIcon::PointingHand);
    if r.clicked() {
        ui.memory_mut(|m| m.toggle_popup(id));
    }
    let mut sonuc = None;
    egui::popup::popup_above_or_below_widget(ui, id, &r, egui::AboveOrBelow::Above, egui::PopupCloseBehavior::CloseOnClick, |ui| {
        ui.set_min_width(en.max(150.0));
        for (i, m) in l.iter().enumerate() {
            if tema::menu_satiri(ui, if i == secili { "\u{E73E}" } else { "" }, m, i == secili).clicked() {
                sonuc = Some(i);
            }
        }
    });
    sonuc
}
fn anlik(t: f64) -> String {
    let t = (t.max(0.0) * 10.0).floor();
    format!("{}{}{}", saat(t / 10.0), iki(",", "."), t as u64 % 10)
}

impl Program {
    fn degis(&mut self, neden: &'static str) {
        let simdi = Instant::now();
        let ayni = !neden.is_empty() && self.son_neden.0 == neden && simdi.duration_since(self.son_neden.1).as_millis() < 900;
        self.son_neden = (neden, simdi);
        if !ayni {
            self.geri.push(self.b.clone());
            if self.geri.len() > 300 {
                self.geri.remove(0);
            }
        }
        self.ileri.clear();
        self.kaydedildi = false;
    }
    fn geri_al(&mut self, ileri: bool) {
        let t = self.yerim();
        let (a, b) = if ileri { (&mut self.ileri, &mut self.geri) } else { (&mut self.geri, &mut self.ileri) };
        if let Some(x) = a.pop() {
            b.push(std::mem::replace(&mut self.b, x));
            self.son_neden.0 = "";
            self.kaydedildi = false;
            self.ima = self.bul(t);
            self.yenile();
        }
    }
    fn plan(&self) -> Plan {
        Plan::yap(&self.film, &self.b.l, self.d.kip == 0, self.d.cikti())
    }

    // Şeritteki yer: bütün parçalar uç uca, atılacaklar dahil.
    fn toplam(&self) -> f64 {
        self.b.l.iter().map(Parca::boy).sum()
    }
    fn parca_basi(&self, i: usize) -> f64 {
        self.b.l[..i.min(self.b.l.len())].iter().map(Parca::boy).sum()
    }
    fn yerim(&self) -> f64 {
        self.b.l.get(self.ima.0).map_or(0.0, |p| self.parca_basi(self.ima.0) + (self.ima.1 - p.bas).clamp(0.0, p.boy()))
    }
    fn bul(&self, t: f64) -> (usize, f64) {
        let mut t = t.max(0.0);
        let n = self.b.l.len();
        for (i, p) in self.b.l.iter().enumerate() {
            if t < p.boy() - 1e-6 || i + 1 == n {
                return (i, p.bas + t.min(p.boy()));
            }
            t -= p.boy();
        }
        (0, 0.0)
    }

    fn calistir(&mut self) {
        let p = self.plan();
        if p.aralik.is_empty() {
            return;
        }
        let mut t = p.cikista(self.ima.0, self.ima.1);
        if t > p.sure() - 0.05 {
            t = 0.0;
        }
        self.oynat.oynat(p.aralik, t);
        self.caliyordu = true;
    }
    fn durdur(&mut self) {
        self.caliyordu = false;
        if let Some(p) = self.b.l.get(self.ima.0) {
            // Parçanın tam bitişinde son karesi durur.
            let t = self.ima.1.min(p.son - 0.5 / self.film[p.film].kunye.fps).max(p.bas);
            self.oynat.dur(p.film, t);
        }
    }
    fn git(&mut self, t: f64) {
        self.ima = self.bul(t.clamp(0.0, self.toplam()));
        self.durdur();
    }
    /// Parçalar değişti: çalıyorsa yeni hâliyle sürer.
    fn yenile(&mut self) {
        self.ima.0 = self.ima.0.min(self.b.l.len().saturating_sub(1));
        self.oynat.sessiz(self.b.sessiz);
        if self.caliyordu && self.b.l.iter().any(|p| !p.atik) {
            self.calistir();
        } else {
            self.durdur();
        }
    }
    fn bol(&mut self) -> bool {
        let (i, t) = self.ima;
        let Some(p) = self.b.l.get(i).cloned() else { return false };
        if t - p.bas < EN_KISA || p.son - t < EN_KISA {
            return false;
        }
        self.b.l[i].son = t;
        self.b.l.insert(i + 1, Parca { bas: t, ..p });
        self.ima = (i + 1, t);
        true
    }
    fn bol_dugme(&mut self, k: &mut Kabuk) {
        self.degis("");
        if self.bol() {
            self.yenile();
        } else {
            self.geri.pop();
            k.soyle(iki("Burası zaten bir kesim yeri.", "There is already a cut here."));
        }
    }
    /// Çizginin bir yanındaki her şeyi atar.
    fn yani_at(&mut self, once: bool, k: &mut Kabuk) {
        self.degis("");
        self.bol();
        let (i, t) = self.ima;
        let Some(p) = self.b.l.get(i) else { return };
        // Çizgi parçanın sonuna dayandıysa o parça da önce sayılır.
        let sinir = if p.son - t < EN_KISA { i + 1 } else { i };
        let mut n = 0;
        for (j, p) in self.b.l.iter_mut().enumerate() {
            if (j < sinir) == once && !p.atik {
                p.atik = true;
                n += 1;
            }
        }
        if n == 0 {
            self.b = self.geri.pop().unwrap_or_default();
            self.ima = self.bul(self.yerim());
            k.soyle(iki("O yanda atılacak bir şey yok.", "There is nothing to cut on that side."));
        } else {
            self.yenile();
        }
    }
    fn parca_at(&mut self) {
        if self.ima.0 < self.b.l.len() {
            self.degis("");
            let p = &mut self.b.l[self.ima.0];
            p.atik = !p.atik;
            self.yenile();
        }
    }
    fn dondur(&mut self) {
        self.degis("don");
        self.b.don = (self.b.don + 1) % 4;
    }
    fn ses_degis(&mut self) {
        self.degis("ses");
        self.b.sessiz = !self.b.sessiz;
        self.oynat.sessiz(self.b.sessiz);
    }

    fn video_sec(&mut self, k: &Kabuk) {
        if self.sec.is_none() && self.yukle.is_none() {
            self.sec = Some(k.sec(iki("Video seç", "Choose videos"), (iki("Videolar", "Videos"), film::SUZGEC), Neyi::Coklu));
        }
    }
    fn yukle(&mut self, l: Vec<PathBuf>, k: &mut Kabuk) {
        if l.is_empty() || self.yukle.is_some() {
            return;
        }
        let hazir: Vec<_> = l.into_iter().map(|y| (self.film.iter().find(|f| f.yol == y).cloned(), y)).collect();
        self.yukle = Some(Is::basla(&k.ctx, move |_| hazir.into_iter().map(|(f, y)| (y.clone(), f.or_else(|| isle::film_oku(&y)))).collect()));
    }
    fn yuklendi(&mut self, l: Vec<(PathBuf, Option<Film>)>, k: &mut Kabuk) {
        let ilk = self.b.l.is_empty();
        let t = self.toplam();
        let mut olmayan = vec![];
        let mut eklendi = false;
        for (y, f) in l {
            let Some(f) = f else {
                olmayan.push(dosya::ad(&y));
                continue;
            };
            if !ilk && !eklendi {
                self.degis("");
            }
            eklendi = true;
            let i = self.film.iter().position(|x| x.yol == y).unwrap_or_else(|| {
                self.dalga.push(if f.kunye.ses { kucuk::dalga(y, f.kunye.sure, self.dur.clone(), &k.ctx) } else { Default::default() });
                self.film.push(f.clone());
                self.film.len() - 1
            });
            self.b.l.push(Parca { film: i, bas: 0.0, son: f.kunye.sure, atik: false });
        }
        if eklendi {
            let d: Vec<_> = self.film.iter().map(|f| f.yol.clone()).collect();
            self.oynat.dosyalar(d.clone());
            self.kucuk.dosyalar(d);
            self.tam = true;
            self.git(if ilk { 0.0 } else { t });
        }
        if let Some(a) = olmayan.first() {
            k.soyle(if olmayan.len() == 1 { ikif!("Windows {} dosyasını açamıyor.", "Windows can't open {}.", a) } else { ikif!("{} dosya açılamadı.", "{} files couldn't be opened.", olmayan.len()) });
        }
    }
    fn bastan(&mut self, ctx: &egui::Context) {
        self.dur.store(true, Relaxed);
        self.dur = Default::default();
        (self.film, self.dalga, self.b, self.geri, self.ileri) = (vec![], vec![], Belge::default(), vec![], vec![]);
        self.oynat = Oynat::yeni(ctx);
        self.kucuk = Kucuk::yeni(ctx);
        self.resim.clear();
        (self.ima, self.gor, self.tam, self.tut) = ((0, 0.0), [0.0, 1.0], true, None);
        (self.caliyordu, self.kaydedildi) = (false, true);
    }

    fn kaydet(&mut self, k: &mut Kabuk) {
        if self.b.l.is_empty() || self.yer.is_some() || self.uret.is_some() {
            return;
        }
        let p = self.plan();
        let Some(a) = p.aralik.first() else {
            return k.soyle(iki("Hepsi atılacak görünüyor. En az bir parça kalsın.", "Everything is cut out. Keep at least one piece."));
        };
        if self.d.cikti() == Cikti::Ses && !p.aralik.iter().any(|a| self.film[a.0].kunye.ses) {
            return k.soyle(iki("Bu videoda ses yok.", "This video has no sound."));
        }
        if self.caliyordu {
            self.durdur();
        }
        let f = &self.film[a.0];
        let uz = dosya::uzanti(&f.yol);
        let uz = match self.d.cikti() {
            Cikti::Ses => "m4a",
            _ if p.kayipsiz && ["mov", "m4v"].contains(&uz.as_str()) => &uz,
            _ => "mp4",
        };
        let ad = format!("{} {}", f.yol.file_stem().unwrap_or_default().to_string_lossy(), iki("(kesilmiş)", "(cut)"));
        self.yer = Some(k.kaydet_yeri(iki("Nereye kaydedilsin?", "Where should it be saved?"), &ad, if uz == "m4a" { iki("Ses", "Audio") } else { iki("Video", "Video") }, uz));
    }
    fn yaz(&mut self, cik: PathBuf, k: &Kabuk) {
        let s = Siparis { film: self.film.clone(), plan: self.plan(), cikti: self.d.cikti(), don: self.b.don, sessiz: self.b.sessiz, cik };
        if !s.plan.aralik.is_empty() {
            self.uret = Some((Is::basla(&k.ctx, move |p| s.yap(p)), Instant::now()));
        }
    }

    fn tuslar(&mut self, k: &mut Kabuk) {
        let c = k.ctx.clone();
        if k.soru_acik() || self.uret.is_some() || c.memory(|m| m.any_popup_open()) {
            return;
        }
        let bas = |m, t| c.input_mut(|i| i.consume_key(m, t));
        if self.biten.is_some() {
            if bas(Modifiers::NONE, Key::Escape) || bas(Modifiers::NONE, Key::Enter) {
                self.biten = None;
            }
            return;
        }
        if bas(Modifiers::COMMAND, Key::O) {
            self.video_sec(k);
        }
        if self.b.l.is_empty() || k.ayarlar_acik || c.wants_keyboard_input() {
            return;
        }
        if bas(Modifiers::COMMAND, Key::S) {
            self.kaydet(k);
        }
        if bas(Modifiers::COMMAND, Key::Z) {
            self.geri_al(false);
        }
        if bas(Modifiers::COMMAND, Key::Y) {
            self.geri_al(true);
        }
        if bas(Modifiers::NONE, Key::S) {
            self.bol_dugme(k);
        }
        if bas(Modifiers::NONE, Key::Delete) {
            self.parca_at();
        }
        if bas(Modifiers::NONE, Key::Space) {
            if self.caliyordu { self.durdur() } else { self.calistir() }
        }
        let fps = self.b.l.get(self.ima.0).map_or(30.0, |p| self.film[p.film].kunye.fps);
        for (t, y) in [(Key::ArrowLeft, -1.0), (Key::ArrowRight, 1.0)] {
            // Basılı tutunca hızlı geçilir.
            for (m, d) in [(Modifiers::SHIFT, 1.0 / fps), (Modifiers::NONE, 1.0)] {
                if bas(m, t) {
                    self.git(self.yerim() + y * d);
                }
            }
        }
        if bas(Modifiers::NONE, Key::Home) {
            self.git(0.0);
        }
        if bas(Modifiers::NONE, Key::End) {
            self.git(self.toplam());
        }
    }

    fn karsila(&mut self, ui: &mut Ui, k: &mut Kabuk) {
        let r = ui.max_rect();
        let c = r.center();
        let p = ui.painter();
        // Küçük örnek: üç parça, ortadaki çıkarılmış.
        let y = c.y - 96.0;
        for (a, b, atik) in [(-210.0, -74.0, false), (-68.0, 40.0, true), (46.0, 210.0, false)] {
            let q = Rect::from_min_max(pos2(c.x + a, y - 28.0), pos2(c.x + b, y + 28.0));
            p.rect_filled(q, 9.0, if atik { ton::kart().gamma_multiply(0.6) } else { ton::kart2() });
            let mut x = q.left() + 20.0;
            while x < q.right() - 8.0 {
                p.circle_filled(pos2(x, q.center().y + ((x - c.x) * 0.045).sin() * 11.0), 5.0, if atik { ton::kenar() } else { ton::acik() });
                x += 26.0;
            }
        }
        for x in [-71.0, 43.0] {
            p.vline(c.x + x, y - 34.0..=y + 38.0, Stroke::new(2.0_f32, Color32::WHITE));
            p.text(pos2(c.x + x, y - 44.0), Align2::CENTER_CENTER, "\u{E8C6}", simge_yazi(15.0), ton::yazi());
        }
        p.text(pos2(c.x, c.y - 20.0), Align2::CENTER_CENTER, iki("Videonun istemediğin yerini kes", "Cut out the parts you don't want"), kalin(24.0), ton::yazi());
        p.text(pos2(c.x, c.y + 13.0), Align2::CENTER_CENTER, iki("Videoyu buraya bırak. Kalitesi bozulmaz, asıl dosyana dokunulmaz.", "Drop a video here. Quality stays the same and your original is never touched."), harf(15.0), ton::sonuk());
        ui.allocate_new_ui(UiBuilder::new().max_rect(Rect::from_center_size(pos2(c.x, c.y + 62.0), vec2(200.0, 44.0))), |ui| {
            let m = if self.yukle.is_some() { iki("Açılıyor…", "Opening…") } else { iki("Video aç", "Open video") };
            if tema::dugme(ui, "\u{E8B2}", m, Tur::Ana, 44.0, 200.0).on_hover_text("Ctrl+O").clicked() {
                self.video_sec(k);
            }
        });
    }

    fn ust_sira(&mut self, ui: &mut Ui, k: &mut Kabuk) {
        let m = if self.yukle.is_some() { iki("Açılıyor…", "Opening…") } else { iki("Video ekle", "Add video") };
        if tema::dugme(ui, tema::ikon::EKLE, m, Tur::Sade, 34.0, 0.0).on_hover_text(iki("Şeridin sonuna eklenir (Ctrl+O)", "Added to the end of the strip (Ctrl+O)")).clicked() {
            self.video_sec(k);
        }
        if tema::dugme(ui, "\u{E7AD}", iki("Döndür", "Rotate"), Tur::Sade, 34.0, 0.0).clicked() {
            self.dondur();
        }
        let (i, m) = if self.b.sessiz { ("\u{E74F}", iki("Ses kapalı", "Sound off")) } else { (tema::ikon::SES, iki("Ses açık", "Sound on")) };
        if tema::dugme(ui, i, m, Tur::Sade, 34.0, 0.0).on_hover_text(iki("Kapalıysa kaydedilen video da sessiz olur", "When off, the saved video is silent too")).clicked() {
            self.ses_degis();
        }
        if tema::dugme(ui, tema::ikon::SIFIRLA, iki("Baştan başla", "Start over"), Tur::Sade, 34.0, 0.0).clicked() {
            if self.kaydedildi {
                self.bastan(&k.ctx);
            } else {
                k.sor(1, iki("Baştan başlansın mı?", "Start over?"), iki("Şeritteki kesimler silinir. Asıl videolarına bir şey olmaz.", "The cuts on the strip are cleared. Your original videos stay as they are."), iki("Baştan başla", "Start over"));
            }
        }
        if let Some(p) = self.b.l.get(self.ima.0) {
            let ad = dosya::ad(&self.film[p.film].yol);
            let g = ui.painter().layout(ad, harf(14.0), ton::sonuk(), f32::INFINITY);
            let r = ui.available_rect_before_wrap();
            let en = g.size().x.min(r.width() - 16.0);
            ui.painter().with_clip_rect(r).galley(pos2((r.right() - en - 6.0).max(r.left() + 10.0), r.center().y - g.size().y / 2.0), g, ton::sonuk());
        }
    }

    fn ekran(&mut self, ui: &mut Ui, r: Rect) {
        let d = self.oynat.resim(ui.ctx());
        let Some(pr) = self.b.l.get(self.ima.0).cloned() else { return };
        let don = self.b.don;
        let alan = r.shrink2(vec2(16.0, 2.0));
        let c = ui.interact(r, Id::new("ekran"), Sense::click()).on_hover_cursor(CursorIcon::PointingHand);
        ad_ver(&c, iki("Görüntü", "Picture"));
        if c.clicked() {
            if self.caliyordu { self.durdur() } else { self.calistir() }
        }
        let p = ui.painter_at(r);
        let yok = self.oynat.goruntu_yok(pr.film);
        let b = match (&d, yok) {
            (Some(d), false) => d.size_vec2(),
            _ => vec2(self.film[pr.film].kunye.en as f32, self.film[pr.film].kunye.boy as f32),
        };
        let b = if don % 2 == 1 { vec2(b.y, b.x) } else { b };
        let o = (alan.width() / b.x).min(alan.height() / b.y);
        let q = Rect::from_center_size(alan.center(), b * o);
        if yok {
            p.rect_filled(q, 8.0, ton::kart());
            p.text(q.center() - vec2(0.0, 12.0), Align2::CENTER_CENTER, iki("Windows bu videonun görüntüsünü açamıyor", "Windows can't show this video"), kalin(17.0), ton::yazi());
            let m = if self.film[pr.film].mp4.is_some() { iki("Sesine göre kesebilirsin; Kayıpsız kesim görüntüyü aynen korur.", "You can cut by ear; a Lossless cut keeps the picture as it is.") } else { "" };
            p.text(q.center() + vec2(0.0, 14.0), Align2::CENTER_CENTER, m, harf(14.0), ton::sonuk());
            return;
        }
        let Some(d) = d else { return };
        let mut m = egui::Mesh::with_texture(d.id());
        let kose = [q.left_top(), q.right_top(), q.right_bottom(), q.left_bottom()];
        let uv = [pos2(0.0, 0.0), pos2(1.0, 0.0), pos2(1.0, 1.0), pos2(0.0, 1.0)];
        for (i, k) in kose.into_iter().enumerate() {
            m.vertices.push(egui::epaint::Vertex { pos: k, uv: uv[(i + 4 - don as usize) % 4], color: Color32::WHITE });
        }
        m.add_triangle(0, 1, 2);
        m.add_triangle(0, 2, 3);
        p.add(Shape::mesh(m));
        if pr.atik && !self.caliyordu {
            p.rect_filled(q, 0.0, ton::zemin().gamma_multiply(0.55));
            let g = p.layout_no_wrap(iki("Bu parça atılacak", "This piece is cut out").into(), kalin(16.0), ton::yazi());
            let k = Rect::from_center_size(q.center(), g.size() + vec2(28.0, 16.0));
            p.rect_filled(k, 10.0, ton::kart());
            p.galley(k.min + vec2(14.0, 8.0), g, ton::yazi());
        }
    }

    fn arac_sirasi(&mut self, ui: &mut Ui, k: &mut Kabuk) {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (i, m) = if self.caliyordu { (tema::ikon::DURAKLAT, iki("Duraklat (boşluk)", "Pause (space)")) } else { (tema::ikon::OYNAT, iki("Oynat (boşluk)", "Play (space)")) };
        if tema::ikon_dugme(ui, i, m, Tur::Yan, 40.0, false).clicked() {
            if self.caliyordu { self.durdur() } else { self.calistir() }
        }
        let (q, _) = ui.allocate_exact_size(vec2(124.0, 40.0), Sense::hover());
        let a = ui.painter().text(q.left_center() + vec2(4.0, 0.0), Align2::LEFT_CENTER, anlik(self.yerim()), kalin(16.0), ton::yazi());
        ui.painter().text(pos2(a.right() + 6.0, q.center().y + 1.0), Align2::LEFT_CENTER, format!("/ {}", saat(self.toplam())), harf(13.0), ton::sonuk());
        if tema::dugme(ui, "\u{E8C6}", iki("Böl", "Split"), Tur::Yan, 40.0, 0.0).on_hover_text(iki("Çizginin olduğu yerden ikiye ayırır (S)", "Splits at the line (S)")).clicked() {
            self.bol_dugme(k);
        }
        if tema::dugme(ui, "\u{E892}", iki("Öncesini at", "Cut before"), Tur::Yan, 40.0, 0.0).on_hover_text(iki("Çizgiden önceki her şey çıkar", "Removes everything before the line")).clicked() {
            self.yani_at(true, k);
        }
        if tema::dugme(ui, "\u{E893}", iki("Sonrasını at", "Cut after"), Tur::Yan, 40.0, 0.0).on_hover_text(iki("Çizgiden sonraki her şey çıkar", "Removes everything after the line")).clicked() {
            self.yani_at(false, k);
        }
        let atik = self.b.l.get(self.ima.0).is_some_and(|p| p.atik);
        let (i, m) = if atik { (tema::ikon::SIFIRLA, iki("Geri getir", "Bring back")) } else { (tema::ikon::SIL, iki("Parçayı at", "Remove piece")) };
        if tema::dugme(ui, i, m, Tur::Yan, 40.0, 0.0).on_hover_text(iki("Çizginin üstünde durduğu parça (Delete)", "The piece under the line (Delete)")).clicked() {
            self.parca_at();
        }
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if tema::ikon_dugme(ui, "\u{E7A6}", iki("Yinele (Ctrl+Y)", "Redo (Ctrl+Y)"), Tur::Sade, 38.0, false).clicked() {
                self.geri_al(true);
            }
            if tema::ikon_dugme(ui, "\u{E7A7}", iki("Geri al (Ctrl+Z)", "Undo (Ctrl+Z)"), Tur::Sade, 38.0, false).clicked() {
                self.geri_al(false);
            }
        });
    }

    fn serit(&mut self, ui: &mut Ui, r: Rect, uzun: bool) {
        let c = ui.ctx().clone();
        let sure = self.toplam().max(0.01);
        if self.tut.is_none() {
            if self.tam {
                self.gor = [0.0, sure];
            }
            let en = (self.gor[1] - self.gor[0]).min(sure);
            let b = self.gor[0].clamp(0.0, sure - en);
            self.gor = [b, b + en];
        }
        let q = Rect::from_min_max(pos2(r.left(), r.top() + 20.0), pos2(r.right(), r.bottom() - if uzun { 16.0 } else { 0.0 }));
        // Çalarken çizgi görünür kalır.
        if self.caliyordu && !self.tam {
            let (t, en) = (self.yerim(), self.gor[1] - self.gor[0]);
            if t < self.gor[0] || t > self.gor[1] - en * 0.03 {
                let b = (t - en * 0.1).clamp(0.0, (sure - en).max(0.0));
                self.gor = [b, b + en];
            }
        }
        let g = self.gor;
        let en = g[1] - g[0];
        let olc = en / q.width() as f64;
        let x = |t: f64| q.left() + ((t - g[0]) / olc) as f32;
        let an = |x: f32| g[0] + (x - q.left()) as f64 * olc;
        let bas: Vec<f64> = (0..=self.b.l.len()).map(|i| self.parca_basi(i)).collect();

        let cet = ui.interact(Rect::from_min_max(pos2(r.left(), r.top()), pos2(r.right(), q.top())), Id::new("cetvel"), Sense::click_and_drag()).on_hover_cursor(CursorIcon::ResizeHorizontal);
        ad_ver(&cet, iki("Zaman çizgisi", "Timeline"));
        let ic = ui.interact(q, Id::new("serit"), Sense::click_and_drag());
        ad_ver(&ic, iki("Film şeridi", "Film strip"));

        // Kenara yakın mı?
        let parca = self.b.l.clone();
        let kenar = |f: f32| -> Option<(usize, bool, bool)> {
            let n = parca.len();
            let mut iyi: Option<(f32, usize, bool, bool)> = None;
            for i in 0..n {
                for (t, sol) in [(bas[i], true), (bas[i + 1], false)] {
                    let u = f - x(t);
                    // Sınırın iki yanı ayrı parçanın kenarıdır.
                    if u.abs() > 7.0 || sol && u < 0.0 || !sol && u >= 0.0 && i + 1 < n {
                        continue;
                    }
                    if iyi.is_none_or(|a| u.abs() < a.0) {
                        let ko = if sol { i.checked_sub(1).map(|j| (j, i)) } else { (i + 1 < n).then_some((i, i + 1)) };
                        let ortak = ko.is_some_and(|(a, b)| {
                            let (a, b) = (&parca[a], &parca[b]);
                            a.film == b.film && (a.son - b.bas).abs() < 1e-6
                        });
                        iyi = Some((u.abs(), i, sol, ortak));
                    }
                }
            }
            iyi.map(|a| (a.1, a.2, a.3))
        };
        let ptr = ui.input(|i| i.pointer.hover_pos());
        if cet.drag_started() || cet.is_pointer_button_down_on() && self.tut.is_none() {
            self.tut = Some(Tut::Cetvel);
        }
        if ic.drag_started() {
            if let Some(f) = ui.input(|i| i.pointer.press_origin()) {
                self.tut = Some(match kenar(f.x) {
                    Some((i, sol, ortak)) => {
                        let (i, sol) = if ortak && sol { (i - 1, false) } else { (i, sol) };
                        self.degis("");
                        Tut::Kenar { i, sol, ortak, x0: f.x, once: self.b.l.clone() }
                    }
                    None if self.b.l.len() > 1 => Tut::Tasi { i: self.bul(an(f.x)).0, x0: f.x, basladi: false },
                    None => Tut::Cetvel,
                });
            }
        } else if ic.clicked() {
            if let Some(f) = ic.interact_pointer_pos() {
                self.git(an(f.x));
            }
        }
        if self.tut.is_none() && ic.hovered() {
            if let Some(f) = ptr {
                let k = kenar(f.x).is_some();
                c.set_cursor_icon(if k { CursorIcon::ResizeHorizontal } else { CursorIcon::PointingHand });
                if !k {
                    ic.clone().on_hover_text_at_pointer(anlik(an(f.x)));
                }
            }
        }
        let basili = ui.input(|i| i.pointer.primary_down());
        let mut hedef = None;
        if let (Some(mut t), Some(f)) = (self.tut.take(), ptr.or(ic.interact_pointer_pos()).or(cet.interact_pointer_pos())) {
            match &mut t {
                Tut::Cetvel => {
                    let y = an(f.x).clamp(0.0, sure);
                    if (y - self.yerim()).abs() > 1e-4 || self.caliyordu {
                        self.git(y);
                    }
                    c.set_cursor_icon(CursorIcon::ResizeHorizontal);
                }
                Tut::Kenar { i, sol, ortak, x0, once } => {
                    let (i, dt) = (*i, (f.x - *x0) as f64 * olc);
                    let o = &once[i];
                    let son = self.film[o.film].kunye.sure;
                    let yeni = if *sol {
                        let y = (o.bas + dt).clamp(0.0, o.son - EN_KISA);
                        self.b.l[i].bas = y;
                        (i, y)
                    } else {
                        let ust = if *ortak { once[i + 1].son - EN_KISA } else { son };
                        let y = (o.son + dt).clamp(o.bas + EN_KISA, ust.max(o.bas + EN_KISA));
                        self.b.l[i].son = y;
                        if *ortak {
                            self.b.l[i + 1].bas = y;
                            (i + 1, y)
                        } else {
                            (i, y)
                        }
                    };
                    if yeni != self.ima || self.caliyordu {
                        self.ima = yeni;
                        self.durdur();
                    }
                    c.set_cursor_icon(CursorIcon::ResizeHorizontal);
                }
                Tut::Tasi { i, x0, basladi } => {
                    *basladi |= (f.x - *x0).abs() > 6.0;
                    if *basladi {
                        let t = an(f.x);
                        // Araya gireceği yer: parçaların ortasına göre.
                        let j = (0..self.b.l.len()).filter(|j| (bas[*j] + bas[*j + 1]) / 2.0 < t).count();
                        hedef = Some((*i, j, f.x - *x0));
                        c.set_cursor_icon(CursorIcon::Grabbing);
                    }
                }
            }
            if basili {
                self.tut = Some(t);
            } else {
                match t {
                    Tut::Kenar { once, .. } => {
                        if once == self.b.l {
                            self.geri.pop();
                        }
                        self.durdur();
                    }
                    Tut::Tasi { .. } => {
                        if let Some((i, j, _)) = hedef.take().filter(|(i, j, _)| j != i && *j != i + 1) {
                            self.degis("");
                            let p = self.b.l.remove(i);
                            let j = if j > i { j - 1 } else { j };
                            self.ima = (j, p.bas);
                            self.b.l.insert(j, p);
                            self.durdur();
                        }
                    }
                    _ => {}
                }
                c.request_repaint();
            }
        }
        if ic.contains_pointer() || cet.contains_pointer() {
            let d = ui.input(|i| i.smooth_scroll_delta.y + i.smooth_scroll_delta.x);
            if let (true, Some(f)) = (d != 0.0 && self.tut.is_none(), ptr) {
                let yeni = (en * (-d as f64 * 0.004).exp()).clamp(1.0f64.min(sure), sure);
                let t = an(f.x);
                let b = (t - (t - g[0]) / en * yeni).clamp(0.0, sure - yeni);
                self.gor = [b, b + yeni];
                self.tam = yeni > sure * 0.999;
            }
        }

        // Çizim
        let pt = ui.painter_at(q.expand2(vec2(8.0, 0.0)));
        let bas: Vec<f64> = (0..=self.b.l.len()).map(|i| self.parca_basi(i)).collect();
        let mut istek: Vec<Yer> = vec![];
        for (r, y) in self.kucuk.al().into_iter().map(|(y, r)| (r, y)) {
            if self.resim.len() > 500 {
                self.resim.clear();
            }
            self.resim.insert(y, doku(&c, "kucuk", &r));
        }
        for (i, p) in self.b.l.iter().enumerate() {
            let k = Rect::from_min_max(pos2(x(bas[i]) + 1.5, q.top()), pos2((x(bas[i + 1]) - 1.5).max(x(bas[i]) + 2.5), q.bottom()));
            if k.right() < q.left() - 8.0 || k.left() > q.right() + 8.0 {
                continue;
            }
            let tasinan = hedef.is_some_and(|h| h.0 == i);
            parca_ciz(&pt, k, p, &self.film[p.film], &self.dalga[p.film], olc, q, if tasinan { 0.35 } else { 1.0 }, &self.resim, &mut istek);
            if i == self.ima.0 && self.b.l.len() > 1 {
                ui.painter_at(q.expand(8.0)).rect_stroke(k, 8.0, Stroke::new(2.0_f32, ton::acik()));
            }
        }
        if let Some((i, j, dx)) = hedef {
            let p = &self.b.l[i];
            let k = Rect::from_min_max(pos2(x(bas[i]) + 1.5, q.top()), pos2(x(bas[i + 1]) - 1.5, q.bottom())).translate(vec2(dx, -6.0));
            parca_ciz(&ui.painter_at(q.expand(8.0)), k, p, &self.film[p.film], &self.dalga[p.film], olc, q, 0.85, &self.resim, &mut istek);
            if j != i && j != i + 1 {
                pt.vline(x(bas[j]), q.y_range(), Stroke::new(4.0_f32, ton::parlama()));
            }
        }
        self.kucuk.iste(istek);

        // Makas ve çizgi
        let ix = x(self.yerim());
        if hedef.is_none() && ix > r.left() - 9.0 && ix < r.right() + 9.0 {
            let p = ui.painter();
            p.line_segment([pos2(ix, r.top() + 14.0), pos2(ix, q.bottom() + 3.0)], Stroke::new(2.0_f32, Color32::WHITE));
            let h = c.animate_bool_with_time(Id::new("makas"), cet.hovered() || matches!(self.tut, Some(Tut::Cetvel)), 0.12);
            p.circle_filled(pos2(ix, r.top() + 8.0), 9.0 + h * 1.5, ton::yazi());
            p.text(pos2(ix, r.top() + 8.0), Align2::CENTER_CENTER, "\u{E8C6}", simge_yazi(10.0), ton::koyu());
        }
        if uzun {
            let b = Rect::from_min_max(pos2(r.left(), r.bottom() - 9.0), pos2(r.right(), r.bottom() - 2.0));
            let br = ui.interact(b.expand2(vec2(0.0, 4.0)), Id::new("butun"), Sense::click_and_drag()).on_hover_cursor(CursorIcon::PointingHand);
            ad_ver(&br, iki("Bütün şerit", "Whole strip"));
            let y = |t: f64| b.left() + (t / sure) as f32 * b.width();
            let p = ui.painter();
            p.rect_filled(b, 4.0, ton::kart());
            let g = self.gor;
            p.rect_filled(Rect::from_min_max(pos2(y(g[0]), b.top()), pos2(y(g[1]).max(y(g[0]) + 8.0), b.bottom())), 4.0, ton::kenar());
            p.vline(y(self.yerim()), b.y_range(), Stroke::new(2.0_f32, Color32::WHITE));
            if let Some(f) = br.interact_pointer_pos().filter(|_| br.clicked() || br.dragged()) {
                let t = ((f.x - b.left()) / b.width()).clamp(0.0, 1.0) as f64 * sure;
                let en = self.gor[1] - self.gor[0];
                let gb = (t - en / 2.0).clamp(0.0, sure - en);
                self.gor = [gb, gb + en];
                self.tam = false;
                self.git(t);
            }
        }
    }

    fn alt_sira(&mut self, ui: &mut Ui, k: &mut Kabuk) {
        let p = self.plan();
        let n = self.b.l.iter().filter(|p| !p.atik).count();
        let r = ui.max_rect();
        let ses = self.d.cikti() == Cikti::Ses;
        let ayri = self.d.cikti() == Cikti::Ayri;
        let m = match (n, ses) {
            (0, _) => iki("Hepsi atılacak", "Everything is cut out").to_string(),
            (_, true) => ikif!("Yalnız ses  ·  {}", "Sound only  ·  {}", saat(p.sure() + 0.05)),
            _ if ayri => ikif!("{} ayrı video  ·  {}", "{} separate videos  ·  {}", n, saat(p.sure() + 0.05)),
            _ => ikif!("{} parça kalacak  ·  {}", "Keeping {} pieces  ·  {}", n, saat(p.sure() + 0.05)).replace("Keeping 1 pieces", "Keeping 1 piece"),
        };
        let alt = if n == 0 {
            iki("En az bir parça kalsın", "Keep at least one piece").to_string()
        } else if p.kayipsiz {
            if p.kayma > 0.05 { ikif!("Kalite aynı kalır  ·  {} sn önceden başlar", "Same quality  ·  starts {} s earlier", sayi(p.kayma, 1)) } else { iki("Kalite aynı kalır", "Quality stays the same").into() }
        } else if ses {
            iki("AAC olarak yazılır", "Written as AAC").into()
        } else if self.d.kip == 0 {
            if p.aralik.iter().all(|a| self.film[a.0].mp4.is_some()) { iki("Videolar farklı türde, yeniden işlenecek", "The videos differ, so they will be re-encoded").into() } else { iki("Bu tür kayıpsız kesilemiyor, yeniden işlenecek", "This type can't be cut losslessly, so it is re-encoded").into() }
        } else {
            iki("Yüksek kaliteyle yeniden işlenir", "Re-encoded in high quality").into()
        };
        let a = ui.painter().text(r.left_center() - vec2(0.0, 10.0), Align2::LEFT_CENTER, m, kalin(17.0), ton::yazi());
        let b = ui.painter().text(r.left_center() + vec2(0.0, 12.0), Align2::LEFT_CENTER, alt, harf(14.0), ton::sonuk());
        let not = ui.interact(a.union(b), Id::new("ozet"), Sense::hover());
        if p.kayma > 0.05 {
            not.on_hover_text(iki("Kayıpsız kesim yalnız videonun izin verdiği noktalardan başlayabilir.\nTam istediğin yerden başlasın istersen Kesim: Tam yerinden seç.", "A lossless cut can only start where the video allows it.\nTo start exactly where you want, choose Cut: Exact."));
        }
        ui.allocate_new_ui(UiBuilder::new().max_rect(r).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            ui.spacing_mut().item_spacing.x = 8.0;
            if tema::dugme(ui, tema::ikon::KAYDET, iki("Kaydet", "Save"), Tur::Ana, 46.0, 140.0).on_hover_text("Ctrl+S").clicked() {
                self.kaydet(k);
            }
            let l = [iki("Tek video", "One video"), iki("Her parça ayrı", "Separate files"), iki("Yalnız ses", "Sound only")].map(String::from);
            let i = self.d.cikti.min(2);
            if let Some(y) = acilir(ui, iki("Çıktı", "Output"), &l[i], &l, i) {
                self.d.yaz().cikti = y;
                self.yenile();
            }
            if !ses {
                let l = [iki("Kayıpsız", "Lossless"), iki("Tam yerinden", "Exact")].map(String::from);
                let i = self.d.kip.min(1);
                if let Some(y) = acilir(ui, iki("Kesim", "Cut"), &l[i], &l, i) {
                    self.d.yaz().kip = y;
                    self.yenile();
                }
            }
        });
    }

    fn pencereler(&mut self, k: &mut Kabuk) {
        let c = k.ctx.clone();
        if let Some((i, z)) = self.uret.as_ref().filter(|u| u.1.elapsed().as_millis() > 300) {
            perde(&c, "uretim", 340.0, |ui| {
                ui.label(egui::RichText::new(iki("Video kaydediliyor", "Saving your video")).font(kalin(19.0)));
                ui.add_space(10.0);
                let o = i.pay.oran();
                kabuk::ilerleme(ui, 340.0, o);
                ui.add_space(8.0);
                let mut m = i.pay.metin();
                if m.is_empty() {
                    let g = z.elapsed().as_secs_f64();
                    m = if o > 0.03 && g > 2.0 { ikif!("Yaklaşık {} sn kaldı", "About {} s left", ((g / o as f64) * (1.0 - o as f64)).ceil() as u64) } else { iki("Her şey bu bilgisayarda yapılıyor.", "Everything happens on this computer.").into() };
                }
                ui.label(egui::RichText::new(m).font(harf(14.0)).color(ton::sonuk()));
                ui.add_space(12.0);
                if tema::dugme(ui, tema::ikon::KAPAT, iki("Durdur", "Stop"), Tur::Yan, 38.0, 120.0).clicked() {
                    i.pay.dursun();
                }
            });
            c.request_repaint_after(std::time::Duration::from_millis(60));
        }
        let mut kapat = false;
        if let Some(b) = &self.biten {
            perde(&c, "biten", 400.0, |ui| {
                let n = b.yollar.len();
                let ses = b.yollar.first().is_some_and(|y| dosya::uzanti(y) == "m4a");
                let m = if ses { iki("Ses hazır", "Your audio is ready").to_string() } else if n > 1 { ikif!("{n} video hazır", "{n} videos are ready") } else { iki("Video hazır", "Your video is ready").into() };
                ui.label(egui::RichText::new(m).font(kalin(21.0)));
                ui.add_space(4.0);
                let ad = b.yollar.first().map(|y| dosya::ad(y)).unwrap_or_default();
                ui.label(egui::RichText::new(if n > 1 { format!("{ad} …") } else { ad }).font(harf(15.0)).color(ton::acik()));
                ui.label(egui::RichText::new(format!("{}  ·  {}", saat(b.sure + 0.05), boyut(b.bayt))).font(harf(15.0)).color(ton::sonuk()));
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 8.0;
                    if tema::dugme(ui, "\u{E838}", iki("Klasörde göster", "Show in folder"), Tur::Ana, 42.0, 0.0).clicked() {
                        if let Some(y) = b.yollar.first() {
                            dosya::goster(y);
                        }
                    }
                    if tema::dugme(ui, "", iki("Tamam", "OK"), Tur::Yan, 42.0, 90.0).clicked() {
                        kapat = true;
                    }
                });
            });
        }
        if kapat {
            self.biten = None;
        }
    }
}

/// Bir parçanın resimleri ve ses dalgası.
#[allow(clippy::too_many_arguments)]
fn parca_ciz(pt: &egui::Painter, k: Rect, p: &Parca, f: &Film, d: &Mutex<Dalga>, olc: f64, q: Rect, saydam: f32, resim: &HashMap<Yer, TextureHandle>, istek: &mut Vec<Yer>) {
    let r = 8.0f32.min(k.width() / 2.0);
    pt.rect_filled(k, r, ton::kart().gamma_multiply(saydam));
    let ky = &f.kunye;
    let kw = (k.height() * ky.en as f32 / ky.boy as f32).clamp(26.0, 170.0);
    let yuva = kw as f64 * olc;
    let duzey = (yuva / 0.05).log2().floor().max(0.0) as i32;
    let da = duzey_adim(duzey);
    let x = |t: f64| k.left() + ((t - p.bas) / olc) as f32;
    let gor = k.intersect(q.expand(8.0));
    let an = |x: f32| p.bas + (x - k.left()) as f64 * olc;
    let (m0, m1) = ((an(gor.left()) / yuva).floor() as i64, (an(gor.right()) / yuva).ceil() as i64);
    let renk = if p.atik { Color32::from_gray(62) } else { Color32::WHITE }.gamma_multiply(saydam);
    for m in m0..m1 {
        let t = (m as f64 * yuva).clamp(p.bas, p.son.max(p.bas));
        let y = (p.film, duzey, (t / da).round() as i64);
        let Some(d) = resim.get(&y) else {
            istek.push(y);
            continue;
        };
        let x0 = x(m as f64 * yuva);
        let s = Rect::from_min_max(pos2(x0, k.top()), pos2(x0 + kw, k.bottom()));
        let g = s.intersect(k);
        if g.width() < 0.5 {
            continue;
        }
        let o = (ky.en as f32 / ky.boy as f32) / (kw / k.height());
        let (w, h) = if o > 1.0 { (0.5 / o, 0.5) } else { (0.5, 0.5 * o) };
        let u = |x: f32| 0.5 - w + 2.0 * w * (x - s.left()) / kw;
        let (sol, sag) = (if g.left() <= k.left() + 0.5 { r } else { 0.0 }, if g.right() >= k.right() - 0.5 { r } else { 0.0 });
        let mut c = egui::epaint::RectShape::filled(g, Rounding { nw: sol, sw: sol, ne: sag, se: sag }, renk);
        c.fill_texture_id = d.id();
        c.uv = Rect::from_min_max(pos2(u(g.left()), 0.5 - h), pos2(u(g.right()), 0.5 + h));
        pt.add(c);
    }
    if !ky.ses {
        return;
    }
    let mut a = egui::Mesh::default();
    let d = d.lock().unwrap();
    let renk = if p.atik { ton::sonuk().gamma_multiply(0.35) } else { ton::parlama().gamma_multiply(0.8 * saydam) };
    let mut px = gor.left().max(k.left() + 4.0).floor();
    while px < gor.right().min(k.right() - 4.0) {
        let h = d.tepe(an(px), an(px + 3.0)) * 17.0;
        if h > 0.7 {
            a.add_colored_rect(Rect::from_min_max(pos2(px, k.bottom() - 3.0 - h), pos2(px + 2.0, k.bottom() - 3.0)), renk);
        }
        px += 3.0;
    }
    drop(d);
    pt.add(Shape::mesh(a));
}

impl Uygulama for Program {
    fn her_kare(&mut self, k: &mut Kabuk) {
        let ctx = k.ctx.clone();
        self.d.tik(&ctx);
        let mesgul = self.uret.is_some() || self.biten.is_some() || k.soru_acik();
        let mut v = k.birakilan();
        v.extend(depo::bitti(&mut self.sec, &ctx).unwrap_or_default());
        if !mesgul {
            self.yukle(v, k);
        }
        if let Some(l) = depo::bitti(&mut self.yukle, &ctx) {
            self.yuklendi(l, k);
        }
        if k.cevap(1) {
            self.bastan(&ctx);
        }
        if let Some(Some(y)) = depo::bitti(&mut self.yer, &ctx) {
            self.yaz(y, k);
        }
        if let Some((i, z)) = self.uret.take() {
            let mut i = Some(i);
            match depo::bitti(&mut i, &ctx) {
                Some(Ok(b)) => {
                    self.kaydedildi = true;
                    self.biten = Some(b);
                }
                Some(Err(e)) if e == "durdu" => k.soyle(iki("Durduruldu, dosya yazılmadı.", "Stopped, nothing was written.")),
                Some(Err(e)) => k.soyle(ikif!("Kaydedilemedi: {e}", "Couldn't save: {e}")),
                None => self.uret = i.map(|i| (i, z)),
            }
        }
        if self.caliyordu {
            let p = self.plan();
            if let Some(t) = self.oynat.yer() {
                if let Some(y) = p.parcada(&self.b.l, t) {
                    self.ima = y;
                }
            } else {
                self.caliyordu = false;
                if let Some(y) = p.parcada(&self.b.l, p.sure()) {
                    self.ima = y;
                }
            }
        }
    }
    fn ciz(&mut self, ui: &mut Ui, k: &mut Kabuk) {
        self.tuslar(k);
        let r = ui.max_rect();
        let ust = Rect::from_min_size(r.min, vec2(r.width(), 48.0)).shrink2(vec2(10.0, 0.0));
        ui.allocate_new_ui(UiBuilder::new().max_rect(ust).layout(egui::Layout::right_to_left(egui::Align::Center)), |ui| {
            k.ayar_dugmesi(ui, 34.0);
        });
        if self.b.l.is_empty() {
            ui.allocate_new_ui(UiBuilder::new().max_rect(r.with_min_y(ust.bottom())), |ui| self.karsila(ui, k));
        } else {
            ui.allocate_new_ui(UiBuilder::new().max_rect(ust.with_max_x(ust.right() - 44.0)).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| self.ust_sira(ui, k));
            let alt = Rect::from_min_max(pos2(r.left() + 18.0, r.bottom() - 64.0), pos2(r.right() - 16.0, r.bottom() - 6.0));
            let uzun = !self.tam;
            let serit = Rect::from_min_max(pos2(r.left() + 18.0, alt.top() - if uzun { 102.0 } else { 86.0 }), pos2(r.right() - 18.0, alt.top() - 4.0));
            let arac = Rect::from_min_max(pos2(r.left() + 16.0, serit.top() - 50.0), pos2(r.right() - 16.0, serit.top() - 6.0));
            self.ekran(ui, Rect::from_min_max(pos2(r.left(), ust.bottom()), pos2(r.right(), arac.top() - 4.0)));
            ui.allocate_new_ui(UiBuilder::new().max_rect(arac).layout(egui::Layout::left_to_right(egui::Align::Center)), |ui| self.arac_sirasi(ui, k));
            if !self.b.l.is_empty() {
                self.serit(ui, serit, uzun);
                ui.allocate_new_ui(UiBuilder::new().max_rect(alt), |ui| self.alt_sira(ui, k));
            }
        }
        self.pencereler(k);
    }
    fn ayarlar(&mut self, _ui: &mut Ui, _k: &mut Kabuk) {}
    fn birak(&mut self) {
        self.d.simdi();
    }
}