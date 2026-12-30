//! Bütün programların ortak kabuğu: pencere, tek kopya, ayarlar, dil, renk, haber, soru, tepsi.
//! Program yalnız kendi ekranını çizer (`Uygulama`).

use crate::{
    depo::{Depo, Is},
    dil::{self, iki},
    dosya::{self, Neyi},
    egui::{self, pos2, vec2, Align, Align2, Color32, Id, Layout, Order, Rect, RichText, Sense, Stroke, Ui},
    tema::{self, ikon, kalin, simge_yazi, yazi, yumusak, Tur},
    tepsi::{Olay, Tepsi},
    ton, win,
};
use serde::{Deserialize, Serialize};
use std::{
    path::PathBuf,
    sync::{
        atomic::{AtomicBool, Ordering::Relaxed},
        mpsc::{channel, Receiver},
        Arc,
    },
    time::{Duration, Instant},
};

pub struct Bilgi {
    /// Kilit, veri klasörü ve açılış kaydı adı.
    pub kimlik: &'static str,
    pub ad: (&'static str, &'static str),
    pub surum: &'static str,
    /// 64x64 RGBA; derlemede `yapim` üretir.
    pub simge: &'static [u8],
    pub takim: ton::Takim,
    pub boy: [f32; 2],
    pub en_az: [f32; 2],
    /// Kapatınca saatin yanında çalışmaya devam eder.
    pub tepsili: bool,
    /// Ek yazı tipi aileleri: (aile adı, Windows\Fonts içindeki dosya).
    pub yazilar: &'static [(&'static str, &'static str)],
}
impl Bilgi {
    pub fn adi(&self) -> &'static str {
        iki(self.ad.0, self.ad.1)
    }
}

pub trait Uygulama {
    /// Pencerenin tamamı.
    fn ciz(&mut self, ui: &mut Ui, k: &mut Kabuk);
    /// Ayarlar'a programın kendi satırları.
    fn ayarlar(&mut self, _ui: &mut Ui, _k: &mut Kabuk) {}
    /// Çizimden önce, her karede.
    fn her_kare(&mut self, _k: &mut Kabuk) {}
    fn dil_degisti(&mut self, _k: &mut Kabuk) {}
    /// Pencere kapanırken ya da gizlenirken.
    fn birak(&mut self) {}
}

#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Ayar {
    ingilizce: Option<bool>,
    tepsi_soylendi: bool,
}

struct Soru {
    no: u32,
    baslik: String,
    metin: String,
    evet: String,
}

pub struct Kabuk {
    pub b: &'static Bilgi,
    pub veri: PathBuf,
    pub sahip: isize,
    pub ctx: egui::Context,
    pub ayarlar_acik: bool,
    ayar: Depo<Ayar>,
    haber: Option<(String, Instant, Option<(String, u32)>)>,
    soru: Option<Soru>,
    cevap: Option<(u32, bool)>,
    acilis: Instant,
    pub tepsi: Option<Tepsi>,
    menu: Receiver<u32>,
    birakilan: Vec<PathBuf>,
    acilista: bool,
    cikis: Arc<AtomicBool>,
}

impl Kabuk {
    /// Üstte kısa haber.
    pub fn soyle(&mut self, m: impl Into<String>) {
        self.haber = Some((m.into(), Instant::now(), None));
    }
    /// Düğmeli haber; basılırsa `cevap(no)` true döner ("Geri al" için).
    pub fn soyle_dugme(&mut self, m: impl Into<String>, dugme: &str, no: u32) {
        self.haber = Some((m.into(), Instant::now(), Some((dugme.into(), no))));
    }
    /// Onay sorar; yanıt sonraki karelerde `cevap(no)` ile alınır.
    pub fn sor(&mut self, no: u32, baslik: impl Into<String>, metin: impl Into<String>, evet: &str) {
        self.soru = Some(Soru { no, baslik: baslik.into(), metin: metin.into(), evet: evet.into() });
    }
    pub fn cevap(&mut self, no: u32) -> bool {
        if self.cevap.is_some_and(|c| c.0 == no) {
            return self.cevap.take().is_some_and(|c| c.1);
        }
        false
    }
    pub fn soru_acik(&self) -> bool {
        self.soru.is_some() || self.ayarlar_acik
    }
    /// Pencereye bırakılan ya da programla açılan dosyalar (bir kez verilir).
    pub fn birakilan(&mut self) -> Vec<PathBuf> {
        std::mem::take(&mut self.birakilan)
    }
    pub fn ayar_dugmesi(&mut self, ui: &mut Ui, boy: f32) {
        if tema::ikon_dugme(ui, ikon::AYAR, iki("Ayarlar", "Settings"), Tur::Sade, boy, self.ayarlar_acik).clicked() {
            self.ayarlar_acik = true;
        }
    }
    pub fn sec(&self, baslik: &str, tur: (&str, &str), neyi: Neyi) -> Is<Vec<PathBuf>> {
        let (s, b, t) = (self.sahip, baslik.to_string(), (tur.0.to_string(), tur.1.to_string()));
        Is::basla(&self.ctx, move |_| dosya::sec(s, &b, (&t.0, &t.1), neyi))
    }
    pub fn kaydet_yeri(&self, baslik: &str, ad: &str, tur: &str, uz: &str) -> Is<Option<PathBuf>> {
        let (s, b, a, t, u) = (self.sahip, baslik.to_string(), ad.to_string(), tur.to_string(), uz.to_string());
        Is::basla(&self.ctx, move |_| win::kaydet_penceresi(s, &b, &a, &t, &u))
    }
    pub fn acilista(&self) -> bool {
        self.acilista
    }
    pub fn acilista_yap(&mut self, acik: bool) {
        match win::acilista_yap(self.b.kimlik, acik) {
            Ok(()) => self.acilista = acik,
            Err(e) => self.soyle(e),
        }
    }

    fn ayarlar_ciz(&mut self, u: &mut dyn Uygulama) {
        let ctx = self.ctx.clone();
        let t = yumusak(ctx.animate_bool_with_time(Id::new("ayarlar_t"), self.ayarlar_acik, 0.2));
        if t <= 0.0 {
            return;
        }
        let ek = ctx.screen_rect();
        let mut kapat = false;
        egui::Area::new(Id::new("ayar_perde")).order(Order::Middle).fixed_pos(ek.min).show(&ctx, |ui| {
            let r = ui.allocate_rect(ek, Sense::click_and_drag());
            ui.painter().rect_filled(ek, 0.0, Color32::from_black_alpha((130.0 * t) as u8));
            kapat = r.clicked();
        });
        let en = (ek.width() - 40.0).min(640.0);
        egui::Area::new(Id::new("ayar_panel")).order(Order::Foreground).fixed_pos(pos2(ek.right() - en * t, ek.top())).show(&ctx, |ui| {
            let k = Rect::from_min_size(ui.max_rect().min, vec2(en, ek.height()));
            ui.painter().rect_filled(k, 0.0, ton::yan());
            ui.painter().vline(k.left(), k.y_range(), Stroke::new(1.0_f32, ton::kenar()));
            ui.interact(k, Id::new("ayar_yutucu"), Sense::click());
            let ic = k.shrink2(vec2(24.0, 18.0));
            ui.allocate_new_ui(egui::UiBuilder::new().max_rect(ic), |ui| {
                ui.set_clip_rect(k);
                ui.horizontal(|ui| {
                    ui.label(RichText::new(iki("Ayarlar", "Settings")).font(kalin(22.0)));
                    ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                        if tema::ikon_dugme(ui, ikon::KAPAT, iki("Ayarları kapat", "Close settings"), Tur::Sade, 34.0, false).clicked() {
                            kapat = true;
                        }
                    });
                });
                ui.add_space(8.0);
                egui::ScrollArea::vertical().auto_shrink([false; 2]).show(ui, |ui| {
                    ui.set_width(ic.width() - 10.0);
                    baslik(ui, iki("Dil", "Language"));
                    ui.horizontal(|ui| {
                        for (ad, en) in [("Türkçe", false), ("English", true)] {
                            if cip(ui, ad, dil::ingilizce() == en, 34.0).clicked() && dil::ingilizce() != en {
                                self.ayar.yaz().ingilizce = Some(en);
                                dil::sec(en);
                                ctx.send_viewport_cmd(egui::ViewportCommand::Title(self.b.adi().into()));
                                if let Some(t) = &self.tepsi {
                                    t.ipucu(self.b.adi());
                                }
                                u.dil_degisti(self);
                            }
                        }
                    });
                    if self.b.tepsili {
                        let mut a = self.acilista;
                        if satir_anahtar(ui, &mut a, iki("Windows ile birlikte başla", "Start with Windows"), iki("Pencere açılmaz, saatin yanında bekler.", "No window opens; it waits next to the clock.")) {
                            self.acilista_yap(a);
                        }
                    }
                    u.ayarlar(ui, self);
                    baslik(ui, iki("Renkler", "Colors"));
                    if ton::secici(ui) {
                        tema::boya(&ctx);
                    }
                    ui.add_space(14.0);
                    ui.label(RichText::new(format!("{} {}  ·  Corseus", self.b.adi(), self.b.surum)).font(yazi(13.0)).color(ton::sonuk()));
                    ui.add_space(10.0);
                });
            });
        });
        if self.ayarlar_acik && (kapat || ctx.input(|i| i.key_pressed(egui::Key::Escape))) {
            self.ayarlar_acik = false;
        }
    }

    fn haber_ciz(&mut self) {
        let Some((m, z, d)) = &self.haber else { return };
        let g = z.elapsed().as_secs_f32();
        let omur = if d.is_some() { 7.0 } else { 3.6 + m.chars().count() as f32 * 0.02 };
        if g > omur {
            self.haber = None;
            return;
        }
        let t = yumusak(g / 0.2) * yumusak((omur - g) / 0.3);
        let (m, d) = (m.clone(), d.clone());
        let mut basildi = false;
        egui::Area::new(Id::new("haber")).order(Order::Tooltip).anchor(Align2::CENTER_TOP, vec2(0.0, 18.0 - 10.0 * (1.0 - t))).show(&self.ctx, |ui| {
            ui.set_opacity(t);
            egui::Frame::none()
                .fill(ton::yazi())
                .rounding(10.0)
                .inner_margin(egui::Margin::symmetric(18.0, 11.0))
                .shadow(egui::epaint::Shadow { offset: vec2(0.0, 5.0), blur: 20.0, spread: 0.0, color: Color32::from_black_alpha(90) })
                .show(ui, |ui| {
                    ui.horizontal(|ui| {
                        ui.set_max_width(620.0);
                        ui.label(RichText::new(m).font(kalin(14.5)).color(ton::ustunde(ton::yazi())));
                        if let Some((ad, _)) = &d {
                            basildi = tema::dugme(ui, "", ad, Tur::Ana, 30.0, 0.0).clicked();
                        }
                    });
                });
        });
        if basildi {
            self.cevap = d.map(|d| (d.1, true));
            self.haber = None;
        }
        self.ctx.request_repaint_after(if (0.25..omur - 0.4).contains(&g) { Duration::from_millis(200) } else { Duration::from_millis(16) });
    }
}

/// Ayar bölümü başlığı.
pub fn baslik(ui: &mut Ui, ad: &str) {
    ui.add_space(14.0);
    ui.label(RichText::new(ad).font(kalin(15.0)).color(ton::acik()));
    ui.add_space(2.0);
}

/// Solda ad ve açıklama, sağda anahtar. Değişince `true`.
pub fn satir_anahtar(ui: &mut Ui, d: &mut bool, ad: &str, alt: &str) -> bool {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let en = ui.available_width() - 60.0;
        ui.vertical(|ui| {
            ui.set_width(en);
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(RichText::new(ad).font(yazi(14.5)));
            if !alt.is_empty() {
                ui.label(RichText::new(alt).font(yazi(12.5)).color(ton::sonuk()));
            }
        });
        tema::anahtar(ui, d, ad).changed()
    })
    .inner
}

/// Yuvarlak köşeli seçim düğmesi; seçili olan doludur.
pub fn cip(ui: &mut Ui, metin: &str, secili: bool, boy: f32) -> egui::Response {
    let g = ui.painter().layout_no_wrap(metin.into(), kalin(14.0), Color32::PLACEHOLDER);
    let (q, r) = ui.allocate_exact_size(vec2(g.size().x + boy * 0.85, boy), Sense::click());
    r.widget_info(|| egui::WidgetInfo::selected(egui::WidgetType::RadioButton, ui.is_enabled(), secili, metin));
    let h = ui.ctx().animate_bool_with_time(r.id.with("h"), r.hovered() || r.has_focus(), 0.12);
    let t = ui.ctx().animate_bool_with_time(r.id.with("s"), secili, 0.14);
    let dolgu = tema::ara(tema::ara(ton::kart(), ton::kart2(), h), ton::bakir(), t);
    ui.painter().rect(q, boy * 0.28, dolgu, Stroke::new(1.0_f32, tema::ara(ton::kenar(), ton::acik(), h.max(t))));
    let c = tema::ara(ton::yazi(), ton::ustunde(ton::bakir()), t);
    ui.painter().galley(q.center() - g.size() / 2.0, g, c);
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// İlerleme çubuğu.
pub fn ilerleme(ui: &mut Ui, en: f32, oran: f32) {
    let (k, _) = ui.allocate_exact_size(vec2(en, 8.0), Sense::hover());
    ui.painter().rect_filled(k, 4.0, ton::kenar());
    let o = ui.ctx().animate_value_with_time(ui.id().with("ilerleme"), oran.clamp(0.0, 1.0), 0.15);
    ui.painter().rect_filled(Rect::from_min_size(k.min, vec2(k.width() * o, 8.0)), 4.0, ton::bakir());
}

/// Boş ekran anlatımı: simge, başlık, tek cümle.
pub fn bos(ui: &mut Ui, simge: &str, ad: &str, metin: &str) {
    ui.vertical_centered(|ui| {
        ui.label(RichText::new(simge).font(simge_yazi(44.0)).color(ton::acik()));
        ui.add_space(6.0);
        ui.label(RichText::new(ad).font(kalin(20.0)));
        ui.label(RichText::new(metin).font(yazi(14.5)).color(ton::sonuk()));
    });
}

/// Sayıyı dilin ayırıcılarıyla yazar: 12.345,60 ya da 12,345.60.
pub fn sayi(n: f64, ondalik: usize) -> String {
    let ham = format!("{:.*}", ondalik, n.abs());
    let (tam, kes) = ham.split_once('.').unwrap_or((&ham, ""));
    let (b, o) = if dil::ingilizce() { (',', '.') } else { ('.', ',') };
    let mut s = String::new();
    for (i, c) in tam.chars().enumerate() {
        if i > 0 && (tam.len() - i) % 3 == 0 {
            s.push(b);
        }
        s.push(c);
    }
    if !kes.is_empty() {
        s.push(o);
        s.push_str(kes);
    }
    if n < 0.0 && s.chars().any(|c| c.is_ascii_digit() && c != '0') { format!("-{s}") } else { s }
}

struct Pencere<U> {
    k: Kabuk,
    u: U,
}

impl<U: Uygulama> eframe::App for Pencere<U> {
    fn clear_color(&self, _: &egui::Visuals) -> [f32; 4] {
        ton::zemin().to_normalized_gamma_f32()
    }
    fn update(&mut self, ctx: &egui::Context, _: &mut eframe::Frame) {
        let (k, u) = (&mut self.k, &mut self.u);
        while let Ok(1) = k.menu.try_recv() {
            win::one_getir(k.sahip);
        }
        if ctx.input(|i| i.viewport().close_requested()) {
            k.ayar.simdi();
            u.birak();
            if k.b.tepsili && k.tepsi.is_some() && !k.cikis.load(Relaxed) {
                ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
                win::gizle(k.sahip);
                if !k.ayar.tepsi_soylendi {
                    k.ayar.yaz().tepsi_soylendi = true;
                    k.ayar.simdi();
                    if let Some(t) = &k.tepsi {
                        t.bildir(k.b.adi(), iki("Saatin yanında çalışmaya devam ediyorum. Tamamen kapatmak için simgeye sağ tıkla.", "Still running next to the clock. Right-click the icon to quit."));
                    }
                }
                return;
            }
        }
        let b: Vec<PathBuf> = ctx.input(|i| i.raw.dropped_files.iter().filter_map(|d| d.path.clone()).collect());
        k.birakilan.extend(b);
        u.her_kare(k);
        let t = yumusak(k.acilis.elapsed().as_secs_f32() / 0.22);
        if t < 1.0 {
            ctx.request_repaint();
        }
        egui::CentralPanel::default().frame(egui::Frame::none().fill(ton::zemin())).show(ctx, |ui| {
            ui.set_opacity(t);
            if k.soru.is_some() {
                ui.disable();
            }
            u.ciz(ui, k);
        });
        k.ayarlar_ciz(u);
        if let Some(s) = &k.soru {
            if let Some(e) = tema::onay(ctx, &s.baslik, &s.metin, &s.evet) {
                k.cevap = Some((s.no, e));
                k.soru = None;
                ctx.request_repaint();
            }
        }
        k.haber_ciz();
        k.ayar.tik(ctx);
        if let Some(e) = k.ayar.hata.take() {
            k.soyle(crate::ikif!("Ayar kaydedilemedi: {e}", "Settings could not be saved: {e}"));
        }
        if ctx.input(|i| !i.raw.hovered_files.is_empty()) {
            let p = ctx.layer_painter(egui::LayerId::new(Order::Tooltip, Id::new("birakma")));
            let e = ctx.screen_rect().shrink(10.0);
            p.rect(e, 16.0, ton::zemin().gamma_multiply(0.8), Stroke::new(3.0_f32, ton::acik()));
            p.text(e.center(), Align2::CENTER_CENTER, iki("Bırak, gerisini ben alırım", "Drop it here"), kalin(26.0), ton::yazi());
        }
    }
    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        self.k.ayar.simdi();
        self.u.birak();
        if let Some(t) = &self.k.tepsi {
            t.kaldir();
        }
    }
}

/// Aynı programın ikinci açılışı bu olayla açık olanı öne çağırır.
fn zil_adi(kimlik: &str) -> Vec<u16> {
    let ek = if std::env::var_os("CORSEUS_VERI").is_some() { ".deneme" } else { "" };
    win::genis(&format!("Local\\Corseus.{kimlik}.One{ek}"))
}
fn zil_cal(kimlik: &str) {
    use windows_sys::Win32::{Foundation::CloseHandle, System::Threading::{OpenEventW, SetEvent, EVENT_MODIFY_STATE}, UI::WindowsAndMessaging::AllowSetForegroundWindow};
    unsafe {
        AllowSetForegroundWindow(u32::MAX);
        let h = OpenEventW(EVENT_MODIFY_STATE, 0, zil_adi(kimlik).as_ptr());
        if !h.is_null() {
            SetEvent(h);
            CloseHandle(h);
        }
    }
}
fn zil_bekle(kimlik: &'static str, f: impl Fn() + Send + 'static) {
    use windows_sys::Win32::System::Threading::{CreateEventW, WaitForSingleObject, INFINITE};
    std::thread::spawn(move || unsafe {
        let h = CreateEventW(std::ptr::null(), 0, 0, zil_adi(kimlik).as_ptr());
        while !h.is_null() && WaitForSingleObject(h, INFINITE) == 0 {
            f();
        }
    });
}

/// İstenen boyu ekranın görev çubuğu dışında kalan yerine sığdırır; boyu ve yeri döner.
fn sigdir(boy: [f32; 2]) -> ([f32; 2], Option<[f32; 2]>) {
    use windows_sys::Win32::UI::{HiDpi::GetDpiForSystem, WindowsAndMessaging::{GetSystemMetrics, SM_CXFULLSCREEN, SM_CYFULLSCREEN}};
    let (g, y, o) = unsafe { (GetSystemMetrics(SM_CXFULLSCREEN), GetSystemMetrics(SM_CYFULLSCREEN), GetDpiForSystem()) };
    if g <= 0 || y <= 0 || o == 0 {
        return (boy, None);
    }
    let o = o as f32 / 96.0;
    let (g, y) = (g as f32 / o, y as f32 / o);
    let boy = [boy[0].min(g - 16.0), boy[1].min(y - 12.0)];
    (boy, Some([((g - boy[0]) / 2.0 - 8.0).max(0.0), ((y - boy[1]) / 2.0 - 6.0).max(0.0)]))
}

/// Pencerenin alışılmışın dışındaki hâlleri.
#[derive(Clone, Copy, Default)]
pub struct Bicim {
    /// Başlık çubuğu yok, görev çubuğunda görünmez, hep üstte.
    pub cercevesiz: bool,
    /// Boyutu değişmez.
    pub sabit: bool,
}

/// Programı başlatır; pencere kapanınca döner.
pub fn calistir<U: Uygulama + 'static>(b: &'static Bilgi, kur: impl FnOnce(&mut Kabuk) -> U + 'static) {
    calistir_bicimli(b, Bicim::default(), kur)
}
pub fn calistir_bicimli<U: Uygulama + 'static>(b: &'static Bilgi, bicim: Bicim, kur: impl FnOnce(&mut Kabuk) -> U + 'static) {
    let mut birakilan = Vec::new();
    let mut gizli = false;
    for a in std::env::args_os().skip(1) {
        if a == "--tepside" {
            gizli = b.tepsili;
            std::env::set_var("CORSEUS_GIZLI", "1");
        } else if !a.to_string_lossy().starts_with("--") {
            birakilan.push(PathBuf::from(a));
        }
    }
    if !win::tek_kopya(b.kimlik) {
        zil_cal(b.kimlik);
        return;
    }
    let veri = win::veri_klasoru(b.kimlik);
    let ayar: Depo<Ayar> = Depo::ac(veri.join("ayar.json"));
    dil::sec(ayar.ingilizce.unwrap_or_else(dil::windows_ingilizce));
    ton::kur(&veri, b.takim);
    let (boy, yer) = sigdir(b.boy);
    let mut v = egui::ViewportBuilder::default()
        .with_title(b.adi())
        .with_inner_size(boy)
        .with_min_inner_size([b.en_az[0].min(boy[0]), b.en_az[1].min(boy[1])])
        .with_drag_and_drop(true)
        .with_visible(!gizli)
        .with_icon(egui::IconData { rgba: b.simge.to_vec(), width: 64, height: 64 });
    if bicim.cercevesiz {
        v = v.with_decorations(false).with_taskbar(false).with_always_on_top();
    }
    if bicim.sabit {
        v = v.with_resizable(false);
    }
    if let Some(y) = yer {
        v = v.with_position(y);
    }
    let r = eframe::run_native(
        b.kimlik,
        eframe::NativeOptions { viewport: v, centered: yer.is_none(), multisampling: 4, ..Default::default() },
        Box::new(move |cc| {
            let ctx = cc.egui_ctx.clone();
            tema::kur_ek(&ctx, b.yazilar);
            let sahip = win::tutamac(cc);
            win::baslik(sahip);
            let (ver, menu) = channel();
            let cikis = Arc::new(AtomicBool::new(false));
            let one = {
                let c = ctx.clone();
                move || {
                    win::one_getir(sahip);
                    c.request_repaint();
                }
            };
            zil_bekle(b.kimlik, one.clone());
            let tepsi = b.tepsili.then(|| {
                let (ver, cik) = (ver.clone(), cikis.clone());
                let c = ctx.clone();
                Tepsi::kur(
                    b.kimlik,
                    b.adi(),
                    Box::new(move || vec![(1, iki("Aç", "Open").into()), (0, String::new()), (2, iki("Çık", "Quit").into())]),
                    Box::new(move |o| match o {
                        Olay::Menu(2) => {
                            cik.store(true, Relaxed);
                            // Gizli pencere kapanma isteğini işlemez; önce görev çubuğuna gelir.
                            win::sessiz_getir(sahip);
                            c.send_viewport_cmd(egui::ViewportCommand::Close);
                            c.request_repaint();
                        }
                        Olay::Menu(n) if n != 1 => {
                            let _ = ver.send(n);
                        }
                        _ => {
                            win::one_getir(sahip);
                            c.request_repaint();
                        }
                    }),
                )
            });
            let mut k = Kabuk {
                b,
                veri,
                sahip,
                ctx,
                ayarlar_acik: false,
                ayar,
                haber: None,
                soru: None,
                cevap: None,
                acilis: Instant::now(),
                tepsi,
                menu,
                birakilan,
                acilista: b.tepsili && win::acilista_mi(b.kimlik),
                cikis,
            };
            let u = kur(&mut k);
            Ok(Box::new(Pencere { k, u }))
        }),
    );
    if let Err(e) = r {
        win::hata_kutusu(b.adi(), &crate::ikif!("Pencere açılamadı. Ekran kartı sürücüsü OpenGL desteklemiyor olabilir.\n\n{e}", "The window could not open. Your graphics driver may not support OpenGL.\n\n{e}"));
    }
}
