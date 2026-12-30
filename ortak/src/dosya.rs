//! Dosya işleri: Windows'un seçme penceresi, açma, klasörde gösterme, Geri Dönüşüm Kutusu.

use crate::win::genis;
use std::ffi::c_void;
use std::path::{Path, PathBuf};
use std::ptr::{null, null_mut};
use windows_sys::core::GUID;
use windows_sys::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize, CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED,
    COINIT_DISABLE_OLE1DDE,
};
use windows_sys::Win32::UI::Shell::*;
use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

/// Dosyayı, klasörü ya da `https://` adresini varsayılan programıyla açar.
pub fn ac(hedef: impl AsRef<std::ffi::OsStr>) -> bool {
    let h = genis(&hedef.as_ref().to_string_lossy());
    unsafe { ShellExecuteW(null_mut(), null(), h.as_ptr(), null(), null(), SW_SHOWNORMAL) as isize > 32 }
}

/// Gezgin'i açar ve dosyayı seçili gösterir.
pub fn goster(yol: &Path) {
    use std::os::windows::process::CommandExt;
    let _ = std::process::Command::new("explorer.exe").raw_arg(format!("/select,\"{}\"", yol.display())).spawn();
}

/// Geri Dönüşüm Kutusu'na taşır; kutuya sığmayacaksa hiç silmez ve `false` döner.
pub fn cope(yollar: &[PathBuf]) -> bool {
    if yollar.is_empty() {
        return true;
    }
    let mut l: Vec<u16> = Vec::new();
    for y in yollar {
        l.extend(genis(&y.to_string_lossy()));
    }
    l.push(0);
    unsafe {
        let mut o: SHFILEOPSTRUCTW = std::mem::zeroed();
        o.wFunc = FO_DELETE;
        o.pFrom = l.as_ptr();
        o.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI | FOF_WANTNUKEWARNING) as u16;
        SHFileOperationW(&mut o) == 0 && o.fAnyOperationsAborted == 0
    }
}

/// Aynı adda dosya varsa "ad (2).uz" gibi boş bir ad bulur.
pub fn benzersiz(yol: &Path) -> PathBuf {
    if !yol.exists() {
        return yol.to_path_buf();
    }
    let ad = yol.file_stem().unwrap_or_default().to_string_lossy().into_owned();
    let uz = yol.extension().map(|u| format!(".{}", u.to_string_lossy())).unwrap_or_default();
    (2..).map(|i| yol.with_file_name(format!("{ad} ({i}){uz}"))).find(|y| !y.exists()).unwrap()
}

/// Klasördeki dosyaları alt klasörleriyle toplar; `uz` küçük harfli uzantılar (boş: hepsi).
pub fn topla(yollar: &[PathBuf], uz: &[&str]) -> Vec<PathBuf> {
    let mut l = Vec::new();
    let mut yigin: Vec<PathBuf> = yollar.iter().rev().cloned().collect();
    while let Some(y) = yigin.pop() {
        let Ok(m) = std::fs::symlink_metadata(&y) else { continue };
        if m.file_type().is_symlink() {
            continue;
        }
        if m.is_dir() {
            let mut ic: Vec<PathBuf> = std::fs::read_dir(&y).into_iter().flatten().flatten().map(|e| e.path()).collect();
            ic.sort_by_key(|p| std::cmp::Reverse(p.file_name().unwrap_or_default().to_string_lossy().to_lowercase()));
            yigin.extend(ic);
        } else if uz.is_empty() || uz.contains(&uzanti(&y).as_str()) {
            l.push(y);
        }
    }
    let mut var = std::collections::HashSet::new();
    l.retain(|y| var.insert(y.clone()));
    l
}
pub fn uzanti(y: &Path) -> String {
    y.extension().unwrap_or_default().to_string_lossy().to_lowercase()
}
pub fn ad(y: &Path) -> String {
    y.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// Boyutu okunur yazar.
pub fn boyut(b: u64) -> String {
    let (n, u) = match b {
        0..=1023 => return format!("{b} B"),
        1024..=1_048_575 => (b as f64 / 1024.0, "KB"),
        1_048_576..=1_073_741_823 => (b as f64 / 1_048_576.0, "MB"),
        1_073_741_824..=1_099_511_627_775 => (b as f64 / 1_073_741_824.0, "GB"),
        _ => (b as f64 / 1_099_511_627_776.0, "TB"),
    };
    let s = if n >= 100.0 { format!("{n:.0} {u}") } else { format!("{n:.1} {u}") };
    if crate::dil::ingilizce() { s } else { s.replace('.', ",") }
}

const CLSID_AC: GUID = GUID::from_u128(0xDC1C5A9C_E88A_4DDE_A5A1_60F82A20AEF7);
const IID_AC: GUID = GUID::from_u128(0xD57C7288_D4AD_4768_BE02_9D969532D960);

/// COM nesnesinin `n`. işlevi.
/// # Safety
/// `nesne` geçerli bir COM nesnesi, `T` o yuvanın gerçek imzası olmalı.
pub unsafe fn islev<T: Copy>(nesne: *mut c_void, n: usize) -> T {
    let tablo = *(nesne as *const *const usize);
    std::mem::transmute_copy(&*tablo.add(n))
}
/// # Safety
/// `nesne` boş ya da geçerli bir COM nesnesi olmalı.
pub unsafe fn birak(nesne: *mut c_void) {
    if !nesne.is_null() {
        islev::<unsafe extern "system" fn(*mut c_void) -> u32>(nesne, 2)(nesne);
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Neyi {
    Tek,
    Coklu,
    Klasor,
}

/// Windows'un seçme penceresi; `tur` (ad, "*.png;*.jpg"). Vazgeçilirse boş döner.
/// Pencereyi kilitlememek için arka iş parçacığından çağrılmalı.
pub fn sec(sahip: isize, baslik: &str, tur: (&str, &str), neyi: Neyi) -> Vec<PathBuf> {
    let mut sonuc = Vec::new();
    unsafe {
        let com = CoInitializeEx(null(), (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32);
        let mut d: *mut c_void = null_mut();
        if CoCreateInstance(&CLSID_AC, null_mut(), CLSCTX_INPROC_SERVER, &IID_AC, &mut d) >= 0 && !d.is_null() {
            type Al = unsafe extern "system" fn(*mut c_void, *mut u32) -> i32;
            type Ver = unsafe extern "system" fn(*mut c_void, u32) -> i32;
            type Yazi = unsafe extern "system" fn(*mut c_void, *const u16) -> i32;
            type Goster = unsafe extern "system" fn(*mut c_void, isize) -> i32;
            type Sonuclar = unsafe extern "system" fn(*mut c_void, *mut *mut c_void) -> i32;
            let mut s = 0u32;
            islev::<Al>(d, 10)(d, &mut s);
            // 0x840: gerçek dosya yolu, yol var olmalı.
            let ek = match neyi {
                Neyi::Tek => 0,
                Neyi::Coklu => 0x200,
                Neyi::Klasor => 0x20,
            };
            islev::<Ver>(d, 9)(d, s | ek | 0x840);
            let (ta, tu) = (genis(tur.0), genis(tur.1));
            let suzgec = [ta.as_ptr(), tu.as_ptr()];
            if neyi != Neyi::Klasor {
                type Turler = unsafe extern "system" fn(*mut c_void, u32, *const [*const u16; 2]) -> i32;
                islev::<Turler>(d, 4)(d, 1, &suzgec);
            }
            let b = genis(baslik);
            islev::<Yazi>(d, 17)(d, b.as_ptr());
            if islev::<Goster>(d, 3)(d, sahip) >= 0 {
                let mut dizi: *mut c_void = null_mut();
                if islev::<Sonuclar>(d, 27)(d, &mut dizi) >= 0 && !dizi.is_null() {
                    let mut n = 0u32;
                    islev::<Al>(dizi, 7)(dizi, &mut n);
                    for i in 0..n {
                        let mut oge: *mut c_void = null_mut();
                        type Oge = unsafe extern "system" fn(*mut c_void, u32, *mut *mut c_void) -> i32;
                        if islev::<Oge>(dizi, 8)(dizi, i, &mut oge) >= 0 && !oge.is_null() {
                            let mut ad: *mut u16 = null_mut();
                            type Ad = unsafe extern "system" fn(*mut c_void, u32, *mut *mut u16) -> i32;
                            if islev::<Ad>(oge, 5)(oge, 0x8005_8000, &mut ad) >= 0 && !ad.is_null() {
                                let mut u = 0;
                                while *ad.add(u) != 0 {
                                    u += 1;
                                }
                                sonuc.push(PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(ad, u))));
                                CoTaskMemFree(ad.cast());
                            }
                            birak(oge);
                        }
                    }
                    birak(dizi);
                }
            }
            birak(d);
        }
        if com >= 0 {
            CoUninitialize();
        }
    }
    sonuc
}

/// Masaüstü, Belgeler, İndirilenler, Resimler, Videolar, Müzik; yerleri Windows'tan sorulur.
pub fn kullanici_klasorleri() -> Vec<PathBuf> {
    use windows_sys::Win32::{System::Com::CoTaskMemFree, UI::Shell::*};
    [FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Pictures, FOLDERID_Videos, FOLDERID_Music]
        .iter()
        .filter_map(|f| unsafe {
            let mut p = std::ptr::null_mut();
            let k = SHGetKnownFolderPath(f, 0, std::ptr::null_mut(), &mut p);
            let s = (k == 0).then(|| {
                let n = (0..).take_while(|i| *p.add(*i) != 0).count();
                PathBuf::from(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)))
            });
            CoTaskMemFree(p.cast());
            s
        })
        .collect()
}
