//! Ekranın üstünde duran saydam pencere: bölge seçme, çerçeve, küçük düğme.
//! Açıldığı iş parçacığında kullanılır; olaylar `olaylar` ile sırayla alınır.
use crate::win::genis;
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
    sync::Once,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

pub use windows_sys::Win32::UI::WindowsAndMessaging::{WM_HOTKEY, WM_KEYDOWN, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE, WM_RBUTTONDOWN};

#[derive(Clone, Copy, Debug)]
pub struct Olay {
    pub pencere: isize,
    pub mesaj: u32,
    pub tus: usize,
    /// Pencere içindeki yer (piksel).
    pub x: i32,
    pub y: i32,
}
thread_local!(static SIRA: RefCell<Vec<Olay>> = const { RefCell::new(vec![]) });

/// Kenarlar: sol, üst, sağ, alt.
pub type Alan = [i32; 4];
pub fn birlesik(a: Alan, b: Alan) -> Alan {
    [a[0].min(b[0]), a[1].min(b[1]), a[2].max(b[2]), a[3].max(b[3])]
}
pub fn sisir(a: Alan, n: i32) -> Alan {
    [a[0] - n, a[1] - n, a[2] + n, a[3] + n]
}
pub fn kesisim(a: Alan, b: Alan) -> Alan {
    [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])]
}

/// Bütün ekranları içine alan alan.
pub fn butun_ekranlar() -> Alan {
    unsafe {
        let g = |n| GetSystemMetrics(n);
        let (x, y) = (g(SM_XVIRTUALSCREEN), g(SM_YVIRTUALSCREEN));
        [x, y, x + g(SM_CXVIRTUALSCREEN), y + g(SM_CYVIRTUALSCREEN)]
    }
}
/// Verilen noktanın bulunduğu ekran.
pub fn ekran(x: i32, y: i32) -> Alan {
    unsafe {
        let mut b: MONITORINFO = std::mem::zeroed();
        b.cbSize = size_of::<MONITORINFO>() as u32;
        GetMonitorInfoW(MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST), &mut b);
        let r = b.rcMonitor;
        [r.left, r.top, r.right, r.bottom]
    }
}
pub fn fare() -> (i32, i32) {
    unsafe {
        let mut n = POINT { x: 0, y: 0 };
        GetCursorPos(&mut n);
        (n.x, n.y)
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Tavir {
    /// Klavyeyi ve fareyi alır.
    Odakli,
    /// Fareyi alır ama öne geçmez.
    Tiklanir,
    /// Tıklamalar arkaya geçer.
    Gecirgen,
}
pub enum Imlec {
    Ok,
    Arti,
    El,
}

pub struct Cam {
    h: HWND,
    dc: HDC,
    bmp: HBITMAP,
    eski: HGDIOBJ,
    bit: *mut u8,
    /// Kayıtta gizli: yarı saydamlık yok, biçim bölgeyle verilir.
    duz: bool,
    pub en: i32,
    pub boy: i32,
}
impl Cam {
    pub fn yeni(a: Alan, tavir: Tavir, imlec: Imlec) -> Option<Self> {
        static BIR: Once = Once::new();
        const AD: &str = "CorseusCam";
        unsafe {
            let modul = GetModuleHandleW(null());
            BIR.call_once(|| {
                for (ek, im) in [("0", IDC_ARROW), ("1", IDC_CROSS), ("2", IDC_HAND)] {
                    let ad = genis(&format!("{AD}{ek}"));
                    let mut s: WNDCLASSW = std::mem::zeroed();
                    s.lpfnWndProc = Some(usul);
                    s.hInstance = modul;
                    s.hCursor = LoadCursorW(null_mut(), im);
                    s.lpszClassName = ad.as_ptr();
                    RegisterClassW(&s);
                }
            });
            let ek = match tavir {
                Tavir::Odakli => 0,
                Tavir::Tiklanir => WS_EX_NOACTIVATE,
                Tavir::Gecirgen => WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            };
            let (en, boy) = ((a[2] - a[0]).max(1), (a[3] - a[1]).max(1));
            let sinif = genis(&format!("{AD}{}", imlec as u8));
            let h = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | ek, sinif.as_ptr(), genis("").as_ptr(), WS_POPUP, a[0], a[1], en, boy, null_mut(), null_mut(), modul, null());
            if h.is_null() {
                return None;
            }
            let dc = CreateCompatibleDC(null_mut());
            let mut b: BITMAPINFO = std::mem::zeroed();
            b.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: en, biHeight: -boy, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
            let mut bit = null_mut();
            let bmp = CreateDIBSection(dc, &b, DIB_RGB_COLORS, &mut bit, null_mut(), 0);
            if bmp.is_null() {
                DeleteDC(dc);
                DestroyWindow(h);
                return None;
            }
            let eski = SelectObject(dc, bmp);
            Some(Cam { h, dc, bmp, eski, bit: bit.cast(), duz: false, en, boy })
        }
    }
    pub fn no(&self) -> isize {
        self.h as isize
    }
    /// Önden çarpılmış BGRA pikseller.
    pub fn dilim(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.bit, (self.en * self.boy * 4) as usize) }
    }
    /// Alanı tek renkle doldurur (BGRA, önden çarpılmış).
    pub fn doldur(&mut self, a: Alan, r: [u8; 4]) {
        let a = kesisim(a, [0, 0, self.en, self.boy]);
        if a[0] >= a[2] {
            return;
        }
        let en = self.en as usize;
        let d = self.dilim();
        for y in a[1]..a[3] {
            d[(y as usize * en + a[0] as usize) * 4..][..(a[2] - a[0]) as usize * 4].chunks_exact_mut(4).for_each(|p| p.copy_from_slice(&r));
        }
    }
    /// Önden çarpılmış RGBA resmi üstüne bindirir.
    pub fn bas(&mut self, x: i32, y: i32, en: u32, veri: &[u8]) {
        let (w, h) = (self.en, self.boy);
        let d = self.dilim();
        for (j, s) in veri.chunks_exact(en as usize * 4).enumerate() {
            let y = y + j as i32;
            if y < 0 || y >= h {
                continue;
            }
            for (i, c) in s.chunks_exact(4).enumerate() {
                let x = x + i as i32;
                if x < 0 || x >= w || c[3] == 0 {
                    continue;
                }
                let p = &mut d[((y * w + x) * 4) as usize..][..4];
                let t = 255 - c[3] as u32;
                for (p, c) in p.iter_mut().zip([c[2], c[1], c[0], c[3]]) {
                    *p = (c as u32 + (*p as u32 * t + 127) / 255).min(255) as u8;
                }
            }
        }
    }
    /// Çizileni ekrana verir; `a` yalnız değişen yer.
    pub fn goster(&self, a: Option<Alan>) {
        unsafe {
            if self.duz {
                SetWindowRgn(self.h, self.bolge(), 0);
                ShowWindow(self.h, SW_SHOWNOACTIVATE);
                let dc = GetDC(self.h);
                BitBlt(dc, 0, 0, self.en, self.boy, self.dc, 0, 0, SRCCOPY);
                ReleaseDC(self.h, dc);
                GdiFlush();
                return;
            }
            let a = kesisim(a.unwrap_or([0, 0, self.en, self.boy]), [0, 0, self.en, self.boy]);
            let boy = SIZE { cx: self.en, cy: self.boy };
            let k = RECT { left: a[0], top: a[1], right: a[2], bottom: a[3] };
            let b = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            let i = UPDATELAYEREDWINDOWINFO {
                cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32,
                hdcDst: null_mut(),
                pptDst: null(),
                psize: &boy,
                hdcSrc: self.dc,
                pptSrc: &POINT { x: 0, y: 0 },
                crKey: 0,
                pblend: &b,
                dwFlags: ULW_ALPHA,
                prcDirty: &k,
            };
            UpdateLayeredWindowIndirect(self.h, &i);
            if IsWindowVisible(self.h) == 0 {
                ShowWindow(self.h, SW_SHOWNOACTIVATE);
            }
        }
    }
    pub fn one(&self) {
        unsafe {
            SetForegroundWindow(self.h);
        }
    }
    /// Ekran kaydında ve ekran resminde görünmez olur; Windows desteklemiyorsa `false`.
    /// İlk `goster`den önce çağrılır: Windows bunu `UpdateLayeredWindow` ile çizilen pencereye vermez.
    pub fn kayitta_gizle(&mut self, gizli: bool) -> bool {
        unsafe {
            self.duz = SetLayeredWindowAttributes(self.h, 0, 255, LWA_ALPHA) != 0;
            self.duz && gizli && SetWindowDisplayAffinity(self.h, WDA_EXCLUDEFROMCAPTURE) != 0
        }
    }
    /// Saydam olmayan piksellerden pencere biçimi.
    unsafe fn bolge(&self) -> HRGN {
        let s = std::slice::from_raw_parts(self.bit, (self.en * self.boy * 4) as usize);
        let mut l: Vec<RECT> = vec![];
        for (y, r) in s.chunks_exact(self.en as usize * 4).enumerate() {
            let (y, mut x) = (y as i32, 0);
            let dolu = |x: i32| r[x as usize * 4 + 3] > 127;
            while x < self.en {
                let b = x;
                while x < self.en && dolu(x) {
                    x += 1;
                }
                if x > b {
                    // Üstteki satırın aynısıysa ona eklenir.
                    match l.iter_mut().rev().take(4).find(|k| k.bottom == y && k.left == b && k.right == x) {
                        Some(k) => k.bottom = y + 1,
                        None => l.push(RECT { left: b, top: y, right: x, bottom: y + 1 }),
                    }
                }
                x += 1;
            }
        }
        let h = CreateRectRgn(0, 0, 0, 0);
        for k in l {
            let p = CreateRectRgnIndirect(&k);
            CombineRgn(h, h, p, RGN_OR);
            DeleteObject(p);
        }
        h
    }
    pub fn fareyi_tut(&self, tut: bool) {
        use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
        unsafe {
            if tut {
                SetCapture(self.h);
            } else {
                ReleaseCapture();
            }
        }
    }
}
impl Drop for Cam {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.h);
            SelectObject(self.dc, self.eski);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}

unsafe extern "system" fn usul(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match m {
        WM_KEYDOWN | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_MOUSEMOVE | WM_RBUTTONDOWN => {
            SIRA.with_borrow_mut(|s| s.push(Olay { pencere: h as isize, mesaj: m, tus: w, x: l as i16 as i32, y: (l >> 16) as i16 as i32 }));
            0
        }
        WM_MOUSEACTIVATE if GetWindowLongPtrW(h, GWL_EXSTYLE) as u32 & WS_EX_NOACTIVATE != 0 => MA_NOACTIVATE as LRESULT,
        _ => DefWindowProcW(h, m, w, l),
    }
}

/// En çok `ms` bekler, bu sırada gelen olayları verir.
pub fn olaylar(ms: u32) -> Vec<Olay> {
    unsafe {
        MsgWaitForMultipleObjectsEx(0, null(), ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        let mut m: MSG = std::mem::zeroed();
        while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
            if m.message == WM_HOTKEY {
                SIRA.with_borrow_mut(|s| s.push(Olay { pencere: 0, mesaj: WM_HOTKEY, tus: m.wParam, x: 0, y: 0 }));
            }
            DispatchMessageW(&m);
        }
    }
    SIRA.with_borrow_mut(std::mem::take)
}