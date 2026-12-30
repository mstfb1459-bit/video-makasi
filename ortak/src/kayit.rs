//! Windows kayıt defterini okuma ve yazma.

use crate::win::genis;
use std::ptr::{null, null_mut};
use windows_sys::Win32::System::Registry::*;
pub use windows_sys::Win32::System::Registry::{HKEY, HKEY_CLASSES_ROOT, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, REG_BINARY, REG_DWORD, REG_EXPAND_SZ, REG_SZ};

struct Acik(HKEY);
impl Drop for Acik {
    fn drop(&mut self) {
        unsafe { RegCloseKey(self.0) };
    }
}
fn ac(kok: HKEY, yol: &str) -> Option<Acik> {
    let mut h = null_mut();
    (unsafe { RegOpenKeyExW(kok, genis(yol).as_ptr(), 0, KEY_READ, &mut h) } == 0).then_some(Acik(h))
}
/// UTF-16 ham değeri yazıya çevirir.
pub fn yaziya(v: &[u8]) -> String {
    let u: Vec<u16> = v.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|c| *c != 0).collect();
    String::from_utf16_lossy(&u)
}
/// Anahtardaki bütün değerler: ad, tür, ham içerik.
pub fn degerler(kok: HKEY, yol: &str) -> Vec<(String, u32, Vec<u8>)> {
    let Some(h) = ac(kok, yol) else { return vec![] };
    let mut l = vec![];
    let (mut ad, mut v) = (vec![0u16; 16384], vec![0u8; 65536]);
    for i in 0.. {
        let (mut n, mut b, mut t) = (ad.len() as u32, v.len() as u32, 0);
        match unsafe { RegEnumValueW(h.0, i, ad.as_mut_ptr(), &mut n, null(), &mut t, v.as_mut_ptr(), &mut b) } {
            0 => l.push((String::from_utf16_lossy(&ad[..n as usize]), t, v[..b as usize].to_vec())),
            234 => {} // çok büyük değer: atla
            _ => break,
        }
    }
    l
}
/// Alt anahtarların adları.
pub fn altlar(kok: HKEY, yol: &str) -> Vec<String> {
    let Some(h) = ac(kok, yol) else { return vec![] };
    let mut ad = [0u16; 256];
    (0..)
        .map_while(|i| {
            let mut n = ad.len() as u32;
            (unsafe { RegEnumKeyExW(h.0, i, ad.as_mut_ptr(), &mut n, null(), null_mut(), null_mut(), null_mut()) } == 0).then(|| String::from_utf16_lossy(&ad[..n as usize]))
        })
        .collect()
}
pub fn ham(kok: HKEY, yol: &str, ad: &str) -> Option<Vec<u8>> {
    let (y, a, mut n) = (genis(yol), genis(ad), 0u32);
    let oku = |p: *mut u8, n: &mut u32| unsafe { RegGetValueW(kok, y.as_ptr(), a.as_ptr(), RRF_RT_ANY, null_mut(), p.cast(), n) };
    if oku(null_mut(), &mut n) != 0 {
        return None;
    }
    let mut v = vec![0u8; n as usize + 2];
    n = v.len() as u32;
    (oku(v.as_mut_ptr(), &mut n) == 0).then(|| {
        v.truncate(n as usize);
        v
    })
}
/// Yazı değeri; içindeki %DEĞİŞKENLER% açılmış gelir.
pub fn metin(kok: HKEY, yol: &str, ad: &str) -> Option<String> {
    ham(kok, yol, ad).map(|v| yaziya(&v)).filter(|m| !m.is_empty())
}
pub fn sayi(kok: HKEY, yol: &str, ad: &str) -> Option<u32> {
    ham(kok, yol, ad).filter(|v| v.len() == 4).map(|v| u32::from_le_bytes([v[0], v[1], v[2], v[3]]))
}
pub fn yaz(kok: HKEY, yol: &str, ad: &str, tur: u32, v: &[u8]) -> Result<(), u32> {
    match unsafe { RegSetKeyValueW(kok, genis(yol).as_ptr(), genis(ad).as_ptr(), tur, v.as_ptr().cast(), v.len() as u32) } {
        0 => Ok(()),
        k => Err(k),
    }
}
pub fn yaz_metin(kok: HKEY, yol: &str, ad: &str, m: &str) -> Result<(), u32> {
    yaz(kok, yol, ad, REG_SZ, &genis(m).iter().flat_map(|c| c.to_le_bytes()).collect::<Vec<_>>())
}
/// %DEĞİŞKENLER%i açar.
pub fn genislet(m: &str) -> String {
    let mut c = String::new();
    let mut k = m;
    while let Some((a, b)) = k.split_once('%') {
        c += a;
        match b.split_once('%').and_then(|(ad, s)| Some((std::env::var(ad).ok()?, s))) {
            Some((v, s)) => {
                c += &v;
                k = s;
            }
            None => {
                c.push('%');
                k = b;
            }
        }
    }
    c + k
}