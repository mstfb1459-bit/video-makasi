//! Kâğıda çizim: yazıcı penceresiyle ya da doğrudan PDF dosyasına (Windows'un kendi PDF yazıcısı).
//! Ölçüler milimetredir.

use crate::{dil::iki, win::genis};
use std::{path::PathBuf, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{GlobalFree, RECT},
    Graphics::{Gdi::*, Printing::*},
    Storage::Xps::*,
    System::Memory::{GlobalLock, GlobalUnlock},
    UI::Controls::Dialogs::*,
};

pub enum Nereye {
    /// Windows'un yazıcı seçme penceresi.
    Sor(isize),
    Pdf(PathBuf),
}
#[derive(Clone, Copy, PartialEq)]
pub enum Hiza {
    Sol,
    Orta,
    Sag,
}
pub struct Kagit {
    h: HDC,
    /// Nokta / mm.
    o: (f32, f32),
    /// Yazıcının basamadığı kenar.
    bas: (f32, f32),
    pub en: f32,
    pub boy: f32,
}

const PDF: &str = "Microsoft Print to PDF";
pub const fn renk(h: u32) -> u32 {
    ((h & 0xff) << 16) | (h & 0xff00) | (h >> 16)
}

impl Kagit {
    fn px(&self, k: [f32; 4]) -> RECT {
        let x = |v: f32| ((v - self.bas.0) * self.o.0).round() as i32;
        let y = |v: f32| ((v - self.bas.1) * self.o.1).round() as i32;
        RECT { left: x(k[0]), top: y(k[1]), right: x(k[0] + k[2]), bottom: y(k[1] + k[3]) }
    }
    /// Bir milimetreye düşen nokta: ince çizgiler tam noktaya otursun.
    pub fn nokta(&self) -> (f32, f32) {
        self.o
    }
    /// Yazıyı kutunun enine sığdırarak yazar, kapladığı yüksekliği döner. `ciz` yanlışsa yalnız ölçer.
    pub fn yazi(&self, kutu: [f32; 4], m: &str, punto: f32, tip: &str, kalin: bool, hiza: Hiza, renk_: u32, ciz: bool) -> f32 {
        unsafe {
            let b = -(punto / 72.0 * 25.4 * self.o.1).round() as i32;
            let f = CreateFontW(b, 0, 0, 0, if kalin { 700 } else { 400 }, 0, 0, 0, DEFAULT_CHARSET as _, OUT_DEFAULT_PRECIS as _, CLIP_DEFAULT_PRECIS as _, CLEARTYPE_QUALITY as _, 0, genis(tip).as_ptr());
            let e = SelectObject(self.h, f as _);
            SetTextColor(self.h, renk(renk_));
            SetBkMode(self.h, TRANSPARENT as _);
            let w: Vec<u16> = m.encode_utf16().collect();
            let bayrak = DT_WORDBREAK | DT_NOPREFIX | DT_EXPANDTABS | match hiza { Hiza::Sol => DT_LEFT, Hiza::Orta => DT_CENTER, Hiza::Sag => DT_RIGHT };
            let r = self.px(kutu);
            let mut o = RECT { bottom: r.top + 10, ..r };
            DrawTextW(self.h, w.as_ptr(), w.len() as i32, &mut o, bayrak | DT_CALCRECT);
            if ciz {
                let mut c = RECT { bottom: o.bottom, ..r };
                DrawTextW(self.h, w.as_ptr(), w.len() as i32, &mut c, bayrak);
            }
            SelectObject(self.h, e);
            DeleteObject(f as _);
            (o.bottom - o.top) as f32 / self.o.1
        }
    }
    pub fn dolu(&self, k: [f32; 4], r: u32) {
        unsafe {
            let f = CreateSolidBrush(renk(r));
            FillRect(self.h, &self.px(k), f);
            DeleteObject(f as _);
        }
    }
    pub fn cerceve(&self, k: [f32; 4], kalin: f32, r: u32) {
        let [x, y, e, b] = k;
        for c in [[x, y, e, kalin], [x, y + b - kalin, e, kalin], [x, y, kalin, b], [x + e - kalin, y, kalin, b]] {
            self.dolu(c, r);
        }
    }
    /// RGBA resim; saydam yerler beyaz basılır.
    pub fn resim(&self, k: [f32; 4], rgba: &[u8], en: u32, boy: u32) {
        let v: Vec<u8> = rgba.chunks_exact(4).flat_map(|p| {
            let a = p[3] as u32;
            let c = |x: u8| ((x as u32 * a + 255 * (255 - a)) / 255) as u8;
            [c(p[2]), c(p[1]), c(p[0]), 0]
        }).collect();
        let r = self.px(k);
        unsafe {
            let mut b: BITMAPINFO = std::mem::zeroed();
            b.bmiHeader = BITMAPINFOHEADER { biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32, biWidth: en as i32, biHeight: -(boy as i32), biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..b.bmiHeader };
            SetStretchBltMode(self.h, HALFTONE);
            StretchDIBits(self.h, r.left, r.top, r.right - r.left, r.bottom - r.top, 0, 0, en as i32, boy as i32, v.as_ptr() as _, &b, DIB_RGB_COLORS, SRCCOPY);
        }
    }
}

fn a4(d: &mut DEVMODEW, yatay: bool) {
    unsafe {
        d.dmFields |= DM_PAPERSIZE | DM_ORIENTATION;
        d.Anonymous1.Anonymous1.dmPaperSize = DMPAPER_A4 as i16;
        d.Anonymous1.Anonymous1.dmOrientation = if yatay { DMORIENT_LANDSCAPE as i16 } else { DMORIENT_PORTRAIT as i16 };
        let _ = &d.Anonymous1.Anonymous1;
    }
}

unsafe fn pdf_ac(yatay: bool) -> Option<HDC> {
    let ad = genis(PDF);
    let mut y: PRINTER_HANDLE = std::mem::zeroed();
    if OpenPrinterW(ad.as_ptr(), &mut y, std::ptr::null()) == 0 {
        return None;
    }
    let n = DocumentPropertiesW(null_mut(), y, ad.as_ptr(), null_mut(), std::ptr::null(), 0);
    let mut h = null_mut();
    if n > 0 {
        // u64: DEVMODE hizalı dursun.
        let mut b = vec![0u64; n as usize / 8 + 1];
        let d = b.as_mut_ptr() as *mut DEVMODEW;
        if DocumentPropertiesW(null_mut(), y, ad.as_ptr(), d, std::ptr::null(), DM_OUT_BUFFER) >= 0 {
            a4(&mut *d, yatay);
            DocumentPropertiesW(null_mut(), y, ad.as_ptr(), d, d, DM_OUT_BUFFER | DM_IN_BUFFER);
            h = CreateDCW(genis("WINSPOOL").as_ptr(), ad.as_ptr(), std::ptr::null(), d);
        }
    }
    ClosePrinter(y);
    (!h.is_null()).then_some(h)
}

unsafe fn sor(sahip: isize, yatay: bool) -> Option<HDC> {
    let mut p: PRINTDLGW = std::mem::zeroed();
    p.lStructSize = std::mem::size_of::<PRINTDLGW>() as u32;
    p.Flags = PD_RETURNDEFAULT;
    if PrintDlgW(&mut p) != 0 && !p.hDevMode.is_null() {
        let d = GlobalLock(p.hDevMode) as *mut DEVMODEW;
        if !d.is_null() {
            a4(&mut *d, yatay);
            GlobalUnlock(p.hDevMode);
        }
    }
    p.hwndOwner = sahip as _;
    p.Flags = PD_RETURNDC | PD_NOSELECTION | PD_NOPAGENUMS | PD_USEDEVMODECOPIESANDCOLLATE;
    let oldu = PrintDlgW(&mut p) != 0;
    GlobalFree(p.hDevMode);
    GlobalFree(p.hDevNames);
    (oldu && !p.hDC.is_null()).then_some(p.hDC)
}

/// `hazirla` kâğıdı görüp sayfa sayısını verir, `ciz` her sayfayı çizer. Kullanıcı vazgeçerse `Ok(false)`.
pub fn yazdir(nereye: Nereye, ad: &str, yatay: bool, hazirla: impl FnOnce(&Kagit) -> usize, ciz: impl Fn(usize, &Kagit)) -> Result<bool, String> {
    unsafe {
        let h = match &nereye {
            Nereye::Sor(s) => match sor(*s, yatay) {
                Some(h) => h,
                None => return Ok(false),
            },
            Nereye::Pdf(_) => pdf_ac(yatay).ok_or(iki("Windows'un \"Microsoft Print to PDF\" yazıcısı bulunamadı.", "Windows \"Microsoft Print to PDF\" printer was not found."))?,
        };
        let g = |n: u32| GetDeviceCaps(h, n as i32) as f32;
        let o = (g(LOGPIXELSX) / 25.4, g(LOGPIXELSY) / 25.4);
        let k = Kagit { h, o, bas: (g(PHYSICALOFFSETX) / o.0, g(PHYSICALOFFSETY) / o.1), en: g(PHYSICALWIDTH) / o.0, boy: g(PHYSICALHEIGHT) / o.1 };
        let (adw, yol) = (genis(ad), match &nereye { Nereye::Pdf(y) => genis(&y.to_string_lossy()), _ => vec![0] });
        let mut d: DOCINFOW = std::mem::zeroed();
        d.cbSize = std::mem::size_of::<DOCINFOW>() as i32;
        d.lpszDocName = adw.as_ptr();
        if let Nereye::Pdf(_) = nereye {
            d.lpszOutput = yol.as_ptr();
        }
        let mut hata = StartDocW(h, &d) <= 0;
        if !hata {
            for i in 0..hazirla(&k) {
                if StartPage(h) <= 0 {
                    hata = true;
                    break;
                }
                ciz(i, &k);
                hata |= EndPage(h) <= 0;
            }
            if hata { AbortDoc(h) } else { EndDoc(h) };
        }
        DeleteDC(h);
        if hata { Err(iki("Yazıcı işi almadı.", "The printer did not accept the job.").into()) } else { Ok(true) }
    }
}
