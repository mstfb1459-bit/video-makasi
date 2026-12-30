//! Başlat menüsündeki bütün programlar (Mağaza uygulamaları dahil) ve simgeleri.

use crate::win::genis;
use eframe::egui::ColorImage;
use std::{ffi::c_void, mem::zeroed, ptr::null_mut};
use windows_sys::{
    core::{GUID, HRESULT, PWSTR},
    Win32::{
        Foundation::SIZE,
        Graphics::Gdi::*,
        System::Com::{CoInitializeEx, CoTaskMemFree, COINIT_APARTMENTTHREADED},
        UI::Shell::SHCreateItemFromParsingName,
    },
};

const IID_ITEM: GUID = GUID::from_u128(0x43826d1e_e718_42ee_bc55_a1e261c37bfe);
const IID_ENUM: GUID = GUID::from_u128(0x70629033_e363_4a28_a567_0db78006e6d7);
const BHID_ENUM: GUID = GUID::from_u128(0x94f60519_2850_4924_aa5a_d15e84868039);
const IID_RESIM: GUID = GUID::from_u128(0xbcc18b79_ba16_442f_80c4_8a59c30c463b);

pub type P = *mut c_void;
/// COM nesnesi; bırakılınca sayacı düşer.
pub struct Nesne(pub P);
impl Nesne {
    /// # Safety
    /// T, tablodaki `no` numaralı işlevin gerçek imzası olmalı.
    pub unsafe fn islev<T: Copy>(&self, no: usize) -> T {
        unsafe { std::mem::transmute_copy(&*(*(self.0 as *const *const *const c_void)).add(no)) }
    }
    unsafe fn ad(&self, tur: i32) -> Option<String> {
        unsafe {
            let f: unsafe extern "system" fn(P, i32, *mut PWSTR) -> HRESULT = self.islev(5);
            let mut p: PWSTR = null_mut();
            if f(self.0, tur, &mut p) < 0 || p.is_null() {
                return None;
            }
            let n = (0..).take_while(|i| *p.add(*i) != 0).count();
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            CoTaskMemFree(p.cast());
            Some(s)
        }
    }
}
impl Drop for Nesne {
    fn drop(&mut self) {
        unsafe {
            let f: unsafe extern "system" fn(P) -> u32 = self.islev(2);
            f(self.0);
        }
    }
}
unsafe fn ac(yol: &str, iid: &GUID) -> Option<Nesne> {
    unsafe {
        CoInitializeEx(null_mut(), COINIT_APARTMENTTHREADED as u32);
        let mut p: P = null_mut();
        (SHCreateItemFromParsingName(genis(yol).as_ptr(), null_mut(), iid, &mut p) >= 0 && !p.is_null()).then_some(Nesne(p))
    }
}

/// (görünen ad, açma yolu)
pub fn programlar() -> Vec<(String, String)> {
    let mut l = vec![];
    unsafe {
        let Some(k) = ac("shell:AppsFolder", &IID_ITEM) else { return l };
        let bagla: unsafe extern "system" fn(P, P, *const GUID, *const GUID, *mut P) -> HRESULT = k.islev(3);
        let mut e: P = null_mut();
        if bagla(k.0, null_mut(), &BHID_ENUM, &IID_ENUM, &mut e) < 0 || e.is_null() {
            return l;
        }
        let e = Nesne(e);
        let sira: unsafe extern "system" fn(P, u32, *mut P, *mut u32) -> HRESULT = e.islev(3);
        loop {
            let (mut p, mut n) = (null_mut(), 0);
            if sira(e.0, 1, &mut p, &mut n) != 0 || n == 0 {
                break;
            }
            let o = Nesne(p);
            if let (Some(a), Some(y)) = (o.ad(0), o.ad(0x80018001u32 as i32)) {
                l.push((a, format!("shell:AppsFolder\\{y}")));
            }
        }
    }
    l
}

/// Programın, dosyanın ya da klasörün simgesi. `onizleme`: resim ve belgelerde küçük görüntüsü.
pub fn simge(yol: &str, boy: i32, onizleme: bool) -> Option<ColorImage> {
    unsafe {
        let o = ac(yol, &IID_RESIM)?;
        let al: unsafe extern "system" fn(P, SIZE, i32, *mut HBITMAP) -> HRESULT = o.islev(3);
        let mut h: HBITMAP = null_mut();
        if al(o.0, SIZE { cx: boy, cy: boy }, if onizleme { 0 } else { 4 }, &mut h) < 0 || h.is_null() {
            return None;
        }
        let r = resim(h);
        DeleteObject(h);
        r
    }
}
/// # Safety
/// `h` geçerli bir bitmap olmalı.
pub unsafe fn resim(h: HBITMAP) -> Option<ColorImage> {
    unsafe {
        let mut o: BITMAP = zeroed();
        GetObjectW(h, size_of::<BITMAP>() as i32, (&raw mut o).cast());
        let (en, boy) = (o.bmWidth, o.bmHeight.abs());
        if !(1..=8192).contains(&en) || !(1..=8192).contains(&boy) {
            return None;
        }
        let mut i: BITMAPINFO = zeroed();
        i.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: en, biHeight: -boy, biPlanes: 1, biBitCount: 32, ..zeroed() };
        let mut v = vec![0u8; (en * boy * 4) as usize];
        let dc = GetDC(null_mut());
        let n = GetDIBits(dc, h, 0, boy as u32, v.as_mut_ptr().cast(), &mut i, DIB_RGB_COLORS);
        ReleaseDC(null_mut(), dc);
        if n == 0 {
            return None;
        }
        let saydam_yok = v.chunks_exact(4).all(|p| p[3] == 0);
        v.chunks_exact_mut(4).for_each(|p| {
            p.swap(0, 2);
            if saydam_yok {
                p[3] = 255;
            }
        });
        // Windows bazı simgeleri saydamlıkla çarpılmış, bazılarını ham verir.
        let ham = v.chunks_exact(4).any(|p| p[0].max(p[1]).max(p[2]) > p[3]);
        use eframe::egui::Color32 as C;
        let renk = |p: &[u8]| if ham { C::from_rgba_unmultiplied(p[0], p[1], p[2], p[3]) } else { C::from_rgba_premultiplied(p[0], p[1], p[2], p[3]) };
        Some(ColorImage { size: [en as usize, boy as usize], pixels: v.chunks_exact(4).map(renk).collect() })
    }
}
