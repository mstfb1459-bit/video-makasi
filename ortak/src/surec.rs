//! Çalışan programlar, program adı ve simgesi.

use crate::win::genis;
use eframe::egui::ColorImage;
use std::{
    ffi::OsString,
    mem::{size_of, zeroed},
    os::windows::ffi::OsStringExt,
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::{CloseHandle, FILETIME, INVALID_HANDLE_VALUE},
    Graphics::Gdi::*,
    Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW},
    System::{Diagnostics::ToolHelp::*, ProcessStatus::*, Threading::*},
    UI::{Shell::*, WindowsAndMessaging::*},
};

#[derive(Clone, Debug)]
pub struct Surec {
    pub pid: u32,
    pub ust: u32,
    pub ad: String,
    /// Erişilemiyorsa boş (Windows'un korumalı süreçleri).
    pub yol: PathBuf,
    pub bellek: u64,
    /// Başladığından beri harcadığı işlemci süresi (saniye).
    pub islemci: f64,
    /// Başlama anı (1601'den beri 100 ns).
    pub dogum: u64,
}

fn zaman(f: FILETIME) -> u64 {
    (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64
}

/// Tek sürecin dosyası, bellek ve işlemci bilgisi.
pub fn bak(pid: u32) -> Option<(PathBuf, u64, f64, u64)> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut b = [0u16; 1024];
        let mut n = b.len() as u32;
        let yol = if QueryFullProcessImageNameW(h, 0, b.as_mut_ptr(), &mut n) != 0 { PathBuf::from(OsString::from_wide(&b[..n as usize])) } else { PathBuf::new() };
        let mut m: PROCESS_MEMORY_COUNTERS_EX = zeroed();
        let bellek = if GetProcessMemoryInfo(h, (&raw mut m).cast(), size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32) != 0 { m.PrivateUsage.min(m.WorkingSetSize) as u64 } else { 0 };
        let mut z: [FILETIME; 4] = zeroed();
        let [d, s, k, c] = &mut z;
        GetProcessTimes(h, d, s, k, c);
        CloseHandle(h);
        Some((yol, bellek, (zaman(z[2]) + zaman(z[3])) as f64 / 1e7, zaman(z[0])))
    }
}

/// Şu an çalışan bütün süreçler.
pub fn hepsi() -> Vec<Surec> {
    let mut l = vec![];
    unsafe {
        let h = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if h == INVALID_HANDLE_VALUE {
            return l;
        }
        let mut e: PROCESSENTRY32W = zeroed();
        e.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut var = Process32FirstW(h, &mut e);
        while var != 0 {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            let (yol, bellek, islemci, dogum) = bak(e.th32ProcessID).unwrap_or_default();
            l.push(Surec { pid: e.th32ProcessID, ust: e.th32ParentProcessID, ad: String::from_utf16_lossy(&e.szExeFile[..n]), yol, bellek, islemci, dogum });
            var = Process32NextW(h, &mut e);
        }
        CloseHandle(h);
    }
    l
}

/// Programın kendi tanıttığı ad ve yapımcısı.
pub fn kunye(yol: &Path) -> (Option<String>, Option<String>) {
    let y = genis(&yol.to_string_lossy());
    unsafe {
        let n = GetFileVersionInfoSizeW(y.as_ptr(), null_mut());
        if n == 0 {
            return (None, None);
        }
        let mut v = vec![0u8; n as usize];
        if GetFileVersionInfoW(y.as_ptr(), 0, n, v.as_mut_ptr().cast()) == 0 {
            return (None, None);
        }
        let sor = |s: &str| {
            let (mut p, mut b) = (null_mut(), 0u32);
            (VerQueryValueW(v.as_ptr().cast(), genis(s).as_ptr(), &mut p, &mut b) != 0 && b > 0).then_some((p, b))
        };
        let dil = sor("\\VarFileInfo\\Translation").filter(|d| d.1 >= 4).map(|d| *(d.0 as *const [u16; 2]));
        let al = |ad: &str| {
            [dil, Some([0x409, 0x4B0]), Some([0x409, 0x4E4]), Some([0, 0x4B0])].into_iter().flatten().find_map(|d| {
                let (p, b) = sor(&format!("\\StringFileInfo\\{:04x}{:04x}\\{ad}", d[0], d[1]))?;
                let s = std::slice::from_raw_parts(p as *const u16, b as usize);
                let m = String::from_utf16_lossy(s.split(|c| *c == 0).next()?).trim().to_string();
                (!m.is_empty()).then_some(m)
            })
        };
        (al("FileDescription"), al("CompanyName"))
    }
}

/// Dosyanın simgesi (program, kısayol ya da belge).
pub fn simge(yol: &Path, boy: i32) -> Option<ColorImage> {
    let y = genis(&yol.to_string_lossy());
    unsafe {
        let mut ic: HICON = null_mut();
        let mut no = 0;
        let mut u = [0u16; 260];
        if y.len() <= 260 {
            u[..y.len()].copy_from_slice(&y);
            PrivateExtractIconsW(u.as_ptr(), 0, boy, boy, &mut ic, &mut no, 1, 0);
        }
        if ic.is_null() {
            let mut b: SHFILEINFOW = zeroed();
            SHGetFileInfoW(y.as_ptr(), 0, &mut b, size_of::<SHFILEINFOW>() as u32, SHGFI_ICON | SHGFI_LARGEICON);
            ic = b.hIcon;
        }
        if ic.is_null() {
            return None;
        }
        let r = simgeden(ic);
        DestroyIcon(ic);
        r
    }
}

/// # Safety
/// `ic` geçerli bir simge tutamacı olmalı; sahibi silmekten kendi sorumludur.
pub unsafe fn simgeden(ic: HICON) -> Option<ColorImage> {
    unsafe {
        let mut b: ICONINFO = zeroed();
        if GetIconInfo(ic, &mut b) == 0 {
            return None;
        }
        let mut o: BITMAP = zeroed();
        GetObjectW(b.hbmColor, size_of::<BITMAP>() as i32, (&raw mut o).cast());
        let (en, boy) = (o.bmWidth, o.bmHeight);
        let mut sonuc = None;
        if (1..=512).contains(&en) && (1..=512).contains(&boy) {
            let dc = GetDC(null_mut());
            let al = |h: HBITMAP| {
                let mut i: BITMAPINFO = zeroed();
                i.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: en, biHeight: -boy, biPlanes: 1, biBitCount: 32, ..zeroed() };
                let mut v = vec![0u8; (en * boy * 4) as usize];
                (GetDIBits(dc, h, 0, boy as u32, v.as_mut_ptr().cast(), &mut i, DIB_RGB_COLORS) != 0).then_some(v)
            };
            if let Some(mut v) = al(b.hbmColor) {
                // Eski simgelerde saydamlık ayrı maskede durur.
                if v.chunks_exact(4).all(|p| p[3] == 0) {
                    let m = al(b.hbmMask).unwrap_or_default();
                    for (i, p) in v.chunks_exact_mut(4).enumerate() {
                        p[3] = if m.get(i * 4).is_some_and(|x| *x != 0) { 0 } else { 255 };
                    }
                }
                v.chunks_exact_mut(4).for_each(|p| p.swap(0, 2));
                sonuc = Some(ColorImage::from_rgba_unmultiplied([en as usize, boy as usize], &v));
            }
            ReleaseDC(null_mut(), dc);
        }
        DeleteObject(b.hbmColor);
        DeleteObject(b.hbmMask);
        sonuc
    }
}

/// Komut satırından program dosyası: tırnaklı, tırnaksız ve boşluklu yollar.
pub fn komuttan(k: &str) -> Option<PathBuf> {
    let k = crate::kayit::genislet(k.trim());
    if let Some(i) = k.strip_prefix('"') {
        return i.split('"').next().filter(|y| !y.is_empty()).map(PathBuf::from);
    }
    let son = k.char_indices().filter(|c| c.1 == ' ').map(|c| c.0).chain([k.len()]);
    for i in son {
        for y in [k[..i].to_string(), format!("{}.exe", &k[..i])] {
            let p = Path::new(&y);
            if p.is_absolute() && p.is_file() {
                return Some(p.into());
            }
        }
    }
    // Dosya yoksa ya da yalnız adı yazılmışsa.
    let ilk = match k.to_lowercase().find(".exe") {
        Some(i) => &k[..i + 4],
        None => k.split(' ').next()?,
    };
    if !ilk.is_empty() && !ilk.contains(['\\', '/']) {
        let s = std::env::var_os("SystemRoot").map(PathBuf::from)?;
        if let Some(p) = [s.join("System32"), s].into_iter().map(|d| d.join(ilk)).find(|p| p.is_file()) {
            return Some(p);
        }
    }
    (!ilk.is_empty()).then(|| ilk.into())
}

/// Kısayolun gösterdiği dosya.
pub fn kisayol(yol: &Path) -> Option<PathBuf> {
    let d = std::fs::read(yol).ok()?;
    let u32_ = |i: usize| d.get(i..i + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    if u32_(0)? != 0x4C {
        return None;
    }
    let bayrak = u32_(0x14)?;
    let mut i = 0x4C;
    if bayrak & 1 != 0 {
        i += 2 + u16::from_le_bytes([*d.get(i)?, *d.get(i + 1)?]) as usize;
    }
    if bayrak & 2 == 0 {
        return None;
    }
    if u32_(i + 8)? & 1 == 0 {
        return None;
    }
    if u32_(i + 4)? >= 0x24 {
        let b = i + u32_(i + 28)?;
        let y = crate::kayit::yaziya(d.get(b..)?);
        if !y.is_empty() {
            return Some(y.into());
        }
    }
    // Eski biçim: Windows'un yerel kod sayfası; ASCII dışı harfte emin olunamaz.
    let b = i + u32_(i + 16)?;
    let y: Vec<u8> = d.get(b..)?.iter().copied().take_while(|c| *c != 0).collect();
    String::from_utf8(y).ok().filter(|y| !y.is_empty()).map(Into::into)
}