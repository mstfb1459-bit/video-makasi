//! Her yerden çalışan klavye kısayolları ve onları seçme düğmesi.
//! Kısayollar kendi iş parçacığında dinlenir; pencere gizliyken de çalışır.

use crate::{
    dil::iki,
    tema::{kalin, yazi},
    ton,
};
use eframe::egui::{self, vec2, Align2, Event, Id, Key, Sense, Stroke, Ui};
use serde::{Deserialize, Serialize};
use std::{
    ptr::null_mut,
    sync::mpsc::{channel, Sender},
};
use windows_sys::Win32::{
    System::Threading::GetCurrentThreadId,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Kisayol {
    pub ctrl: bool,
    pub alt: bool,
    pub shift: bool,
    pub win: bool,
    /// Windows tuş numarası.
    pub tus: u16,
}

pub fn tus_adi(t: u16) -> String {
    match t {
        0x30..=0x39 | 0x41..=0x5A => (t as u8 as char).to_string(),
        0x60..=0x69 => format!("Num {}", t - 0x60),
        0x70..=0x87 => format!("F{}", t - 0x6F),
        VK_SPACE => iki("Boşluk", "Space").into(),
        VK_RETURN => "Enter".into(),
        VK_TAB => "Tab".into(),
        VK_ESCAPE => "Esc".into(),
        VK_BACK => iki("Geri sil", "Backspace").into(),
        VK_DELETE => "Delete".into(),
        VK_INSERT => "Insert".into(),
        VK_HOME => "Home".into(),
        VK_END => "End".into(),
        VK_PRIOR => "Page Up".into(),
        VK_NEXT => "Page Down".into(),
        VK_LEFT => iki("Sol ok", "Left").into(),
        VK_RIGHT => iki("Sağ ok", "Right").into(),
        VK_UP => iki("Yukarı ok", "Up").into(),
        VK_DOWN => iki("Aşağı ok", "Down").into(),
        VK_OEM_COMMA => ",".into(),
        VK_OEM_PERIOD => ".".into(),
        VK_OEM_MINUS => "-".into(),
        VK_OEM_PLUS => "+".into(),
        _ => iki("Tuş", "Key").to_string() + &format!(" {t}"),
    }
}

impl Kisayol {
    pub const fn yeni(ctrl: bool, alt: bool, shift: bool, tus: u16) -> Self {
        Kisayol { ctrl, alt, shift, win: false, tus }
    }
    pub fn adi(&self) -> String {
        let mut s = String::new();
        for (v, a) in [(self.ctrl, "Ctrl"), (self.alt, "Alt"), (self.shift, "Shift"), (self.win, "Win")] {
            if v {
                s += a;
                s += " + ";
            }
        }
        s + &tus_adi(self.tus)
    }
    fn mod_(&self) -> u32 {
        MOD_NOREPEAT | if self.ctrl { MOD_CONTROL } else { 0 } | if self.alt { MOD_ALT } else { 0 } | if self.shift { MOD_SHIFT } else { 0 } | if self.win { MOD_WIN } else { 0 }
    }
}

/// Ekran tuşundan Windows tuş numarası.
pub fn numara(k: Key) -> Option<u16> {
    let a = k.name();
    if a.len() == 1 && a.as_bytes()[0].is_ascii_alphanumeric() {
        return Some(a.as_bytes()[0].to_ascii_uppercase() as u16);
    }
    if let Some(n) = a.strip_prefix('F').and_then(|n| n.parse::<u16>().ok()) {
        return (1..=24).contains(&n).then_some(0x6F + n);
    }
    Some(match k {
        Key::Space => VK_SPACE,
        Key::Enter => VK_RETURN,
        Key::Tab => VK_TAB,
        Key::Backspace => VK_BACK,
        Key::Delete => VK_DELETE,
        Key::Insert => VK_INSERT,
        Key::Home => VK_HOME,
        Key::End => VK_END,
        Key::PageUp => VK_PRIOR,
        Key::PageDown => VK_NEXT,
        Key::ArrowLeft => VK_LEFT,
        Key::ArrowRight => VK_RIGHT,
        Key::ArrowUp => VK_UP,
        Key::ArrowDown => VK_DOWN,
        Key::Comma => VK_OEM_COMMA,
        Key::Period => VK_OEM_PERIOD,
        Key::Minus => VK_OEM_MINUS,
        Key::Plus | Key::Equals => VK_OEM_PLUS,
        _ => return None,
    })
}

const WM_AYARLA: u32 = WM_APP + 1;

pub struct Kisayollar(u32);

type Istek = (i32, Option<Kisayol>, Sender<bool>);

impl Kisayollar {
    /// `dinle(no)`: kısayola basıldı. Çağrı kısayol iş parçacığından gelir ve o an öne geçme hakkı vardır.
    pub fn kur(dinle: impl Fn(i32) + Send + 'static) -> Self {
        let (ver, al) = channel();
        std::thread::spawn(move || unsafe {
            let mut m: MSG = std::mem::zeroed();
            // Mesaj kuyruğu, kimlik verilmeden önce kurulsun.
            PeekMessageW(&mut m, null_mut(), 0, 0, PM_NOREMOVE);
            let _ = ver.send(GetCurrentThreadId());
            while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
                match m.message {
                    WM_HOTKEY => dinle(m.wParam as i32),
                    WM_AYARLA => {
                        let (no, k, yanit) = *Box::from_raw(m.lParam as *mut Istek);
                        UnregisterHotKey(null_mut(), no);
                        let _ = yanit.send(k.is_none_or(|k| RegisterHotKey(null_mut(), no, k.mod_(), k.tus as u32) != 0));
                    }
                    _ => {}
                }
            }
        });
        Kisayollar(al.recv().unwrap_or(0))
    }
    /// Kısayolu kurar ya da kaldırır; başka program kullanıyorsa `false`.
    pub fn ayarla(&self, no: i32, k: Option<Kisayol>) -> bool {
        let (ver, al) = channel();
        let b: *mut Istek = Box::into_raw(Box::new((no, k, ver)));
        unsafe {
            if PostThreadMessageW(self.0, WM_AYARLA, 0, b as isize) == 0 {
                drop(Box::from_raw(b));
                return false;
            }
        }
        al.recv_timeout(std::time::Duration::from_secs(2)).unwrap_or(false)
    }
}

/// Kısayol seçme düğmesi: tıkla, tuşlara bas. Değişince yeni kısayolu verir.
/// Dinlerken kısayollar kapatılmalı ki eski kısayol araya girmesin: `dinliyor(ui.ctx())`.
pub fn secici(ui: &mut Ui, ad: &str, k: Kisayol, en: f32) -> Option<Kisayol> {
    let (r, c) = ui.allocate_exact_size(vec2(en, 38.0), Sense::click());
    let ack = Id::new("kisayol_dinle");
    let acik = ui.ctx().data(|d| d.get_temp::<Id>(ack)) == Some(c.id);
    c.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Button, true, format!("{ad}: {}", k.adi())));
    ui.painter().rect(r, 8.0, if c.hovered() || acik { ton::kart2() } else { ton::kart() }, Stroke::new(if acik { 2.0_f32 } else { 1.0 }, if acik { ton::bakir() } else { ton::kenar() }));
    let m = if acik { iki("Tuşlara bas…", "Press keys…").to_string() } else { k.adi() };
    ui.painter().text(r.center(), Align2::CENTER_CENTER, m, if acik { yazi(14.0) } else { kalin(14.0) }, ton::yazi());
    if c.clicked() {
        ui.ctx().data_mut(|d| if acik { d.remove::<Id>(ack) } else { d.insert_temp(ack, c.id) });
        c.surrender_focus();
        return None;
    }
    if !acik {
        return None;
    }
    if c.clicked_elsewhere() {
        ui.ctx().data_mut(|d| d.remove::<Id>(ack));
        return None;
    }
    ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
    let basilan = ui.input_mut(|i| {
        let b = i.events.iter().find_map(|e| match e {
            Event::Key { key, pressed: true, modifiers, .. } => Some((*key, *modifiers)),
            _ => None,
        });
        i.events.retain(|e| !matches!(e, Event::Key { .. } | Event::Text(_)));
        if b.is_some() {
            i.keys_down.clear();
        }
        b
    });
    let (t, m) = basilan?;
    if t == Key::Escape {
        ui.ctx().data_mut(|d| d.remove::<Id>(ack));
        return None;
    }
    let win = unsafe { GetAsyncKeyState(VK_LWIN as i32) < 0 || GetAsyncKeyState(VK_RWIN as i32) < 0 };
    let y = Kisayol { ctrl: m.ctrl, alt: m.alt, shift: m.shift, win, tus: numara(t)? };
    // Tek başına harf, bütün programlarda o harfi yazılamaz yapardı.
    if !(y.ctrl || y.alt || y.win || (0x70..=0x87).contains(&y.tus)) {
        return None;
    }
    ui.ctx().data_mut(|d| d.remove::<Id>(ack));
    Some(y)
}
pub fn dinliyor(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Id>(Id::new("kisayol_dinle"))).is_some()
}

/// Ayar satırı: solda ad ve açıklama, sağda kısayol düğmesi.
pub fn satir(ui: &mut Ui, ad: &str, alt: &str, k: Kisayol) -> Option<Kisayol> {
    ui.add_space(6.0);
    ui.horizontal(|ui| {
        let en = ui.available_width() - 190.0;
        ui.vertical(|ui| {
            ui.set_width(en);
            ui.spacing_mut().item_spacing.y = 1.0;
            ui.label(egui::RichText::new(ad).font(yazi(14.5)));
            if !alt.is_empty() {
                ui.label(egui::RichText::new(alt).font(yazi(12.5)).color(ton::sonuk()));
            }
        });
        secici(ui, ad, k, 170.0)
    })
    .inner
}

/// Klavyeden basılmış gibi tuş yollar.
pub fn bas(tuslar: &[u16]) {
    let g = |t: u16, birak: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: t, wScan: 0, dwFlags: if birak { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: IMZA } },
    };
    let v: Vec<INPUT> = tuslar.iter().map(|t| g(*t, false)).chain(tuslar.iter().rev().map(|t| g(*t, true))).collect();
    yolla(&v);
}
/// Metni harf harf yazar; klavye dilinden bağımsızdır.
pub fn yaz(metin: &str) {
    let g = |t: u16, birak: bool| INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: 0, wScan: t, dwFlags: KEYEVENTF_UNICODE | if birak { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: IMZA } },
    };
    let v: Vec<INPUT> = metin.encode_utf16().flat_map(|t| [g(t, false), g(t, true)]).collect();
    yolla(&v);
}
/// Kendi yolladığımız tuşları tanımak için işaret.
pub const IMZA: usize = 0x43_52_53;
pub fn yolla(v: &[INPUT]) {
    if !v.is_empty() {
        unsafe { SendInput(v.len() as u32, v.as_ptr(), std::mem::size_of::<INPUT>() as i32) };
    }
}
