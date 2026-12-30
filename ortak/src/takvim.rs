//! Tarih yazımı ve takvimli tarih seçici.

use crate::{
    dil::{iki, ingilizce},
    egui::{self, vec2, Align2, Color32, Id, Rect, RichText, Sense, Stroke, Ui, WidgetInfo, WidgetType},
    tema::{self, ikon, kalin, yazi, Tur},
    ton,
};
use chrono::{Datelike, Days, Local, Months, NaiveDate};

pub fn bugun() -> NaiveDate {
    Local::now().date_naive()
}
pub fn ay_adi(ay: u32) -> &'static str {
    const TR: [&str; 12] = ["Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim", "Kasım", "Aralık"];
    const EN: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
    (if ingilizce() { EN } else { TR })[(ay.clamp(1, 12) - 1) as usize]
}
pub fn ay_kisa(ay: u32) -> String {
    ay_adi(ay).chars().take(3).collect()
}
/// "30 Aralık 2026" ya da "December 30, 2026"
pub fn uzun(d: NaiveDate) -> String {
    if ingilizce() {
        format!("{} {}, {}", ay_adi(d.month()), d.day(), d.year())
    } else {
        format!("{} {} {}", d.day(), ay_adi(d.month()), d.year())
    }
}
pub fn kisa(d: NaiveDate) -> String {
    d.format(iki("%d.%m.%Y", "%Y-%m-%d")).to_string()
}
pub fn ay_basi(d: NaiveDate) -> NaiveDate {
    d.with_day(1).unwrap_or(d)
}
/// Ay ekler; ay kısaysa son güne iner (31 Ocak + 1 = 28 Şubat).
pub fn ay_ekle(d: NaiveDate, n: i32) -> NaiveDate {
    if n >= 0 { d.checked_add_months(Months::new(n as u32)) } else { d.checked_sub_months(Months::new(n.unsigned_abs())) }.unwrap_or(d)
}

/// Tarihi gösteren düğme; basınca takvim açılır. Değişince `true`.
pub fn sec(ui: &mut Ui, id: Id, d: &mut NaiveDate, ad: &str, en: f32) -> bool {
    let once = *d;
    let (k, r) = ui.allocate_exact_size(vec2(en, 38.0), Sense::click());
    let metin = uzun(*d);
    r.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), format!("{ad}: {metin}")));
    let h = ui.ctx().animate_bool_with_time(r.id.with("h"), r.hovered() || r.has_focus(), 0.12);
    ui.painter().rect(k, 8.0, ton::kart(), Stroke::new(1.0_f32, tema::ara(ton::kenar(), ton::acik(), h)));
    ui.painter().text(k.left_center() + vec2(12.0, 0.0), Align2::LEFT_CENTER, &metin, yazi(15.0), ton::yazi());
    ui.painter().text(k.right_center() - vec2(12.0, 0.0), Align2::RIGHT_CENTER, "\u{E787}", tema::simge_yazi(15.0), ton::sonuk());
    let r = r.on_hover_cursor(egui::CursorIcon::PointingHand);
    let (acik, ayk) = (id.with("acik"), id.with("ay"));
    if r.clicked() {
        ui.data_mut(|m| m.insert_temp(ayk, ay_basi(*d)));
        ui.memory_mut(|m| m.toggle_popup(acik));
    }
    egui::popup_below_widget(ui, acik, &r, egui::PopupCloseBehavior::CloseOnClickOutside, |ui| {
        ui.set_width(276.0);
        let mut ay: NaiveDate = ui.data(|m| m.get_temp(ayk)).unwrap_or(ay_basi(*d));
        ui.spacing_mut().item_spacing = vec2(2.0, 2.0);
        ui.horizontal(|ui| {
            for (s, i, n) in [("\u{E892}", iki("Önceki yıl", "Previous year"), -12), (ikon::SOL, iki("Önceki ay", "Previous month"), -1)] {
                if tema::ikon_dugme(ui, s, i, Tur::Sade, 30.0, false).clicked() {
                    ay = ay_ekle(ay, n);
                }
            }
            ui.allocate_ui(vec2(142.0, 30.0), |ui| {
                ui.centered_and_justified(|ui| ui.label(RichText::new(format!("{} {}", ay_adi(ay.month()), ay.year())).font(kalin(14.5))));
            });
            for (s, i, n) in [(ikon::SAG, iki("Sonraki ay", "Next month"), 1), ("\u{E893}", iki("Sonraki yıl", "Next year"), 12)] {
                if tema::ikon_dugme(ui, s, i, Tur::Sade, 30.0, false).clicked() {
                    ay = ay_ekle(ay, n);
                }
            }
        });
        let adlar = if ingilizce() { ["Mo", "Tu", "We", "Th", "Fr", "Sa", "Su"] } else { ["Pt", "Sa", "Ça", "Pe", "Cu", "Ct", "Pz"] };
        let (kutu, _) = ui.allocate_exact_size(vec2(276.0, 20.0 + 6.0 * 34.0), Sense::hover());
        let en = kutu.width() / 7.0;
        for (i, a) in adlar.iter().enumerate() {
            ui.painter().text(kutu.min + vec2(en * (i as f32 + 0.5), 10.0), Align2::CENTER_CENTER, a, yazi(12.0), ton::sonuk());
        }
        let ilk = ay - Days::new(ay.weekday().num_days_from_monday() as u64);
        for i in 0..42u64 {
            let g = ilk + Days::new(i);
            let q = Rect::from_min_size(kutu.min + vec2((i % 7) as f32 * en, 20.0 + (i / 7) as f32 * 34.0), vec2(en, 34.0)).shrink(1.5);
            let c = ui.interact(q, id.with(("gun", i)), Sense::click()).on_hover_cursor(egui::CursorIcon::PointingHand);
            c.widget_info(|| WidgetInfo::labeled(WidgetType::Button, true, uzun(g)));
            let secili = g == *d;
            let dolgu = if secili { ton::bakir() } else if c.hovered() { ton::kart2() } else { Color32::TRANSPARENT };
            ui.painter().rect(q, 7.0, dolgu, if g == bugun() { Stroke::new(1.0_f32, ton::acik()) } else { Stroke::NONE });
            let renk = if secili { ton::ustunde(ton::bakir()) } else if g.month() == ay.month() { ton::yazi() } else { ton::sonuk().gamma_multiply(0.6) };
            ui.painter().text(q.center(), Align2::CENTER_CENTER, g.day(), yazi(14.0), renk);
            if c.clicked() {
                *d = g;
                ui.memory_mut(|m| m.close_popup());
            }
        }
        ui.data_mut(|m| m.insert_temp(ayk, ay));
        if tema::dugme(ui, "", iki("Bugün", "Today"), Tur::Yan, 30.0, 276.0).clicked() {
            *d = bugun();
            ui.memory_mut(|m| m.close_popup());
        }
    });
    *d != once
}
