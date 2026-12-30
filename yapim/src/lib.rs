//! Derleme yardımcısı: simgeyi çizer, exe'ye sürüm bilgisiyle birlikte gömer.

mod logo;

use std::{env, fmt::Write, fs, path::PathBuf, process::Command};

/// `build.rs` içinden çağrılır. `renk`: üst, sol, sağ yüz ve çizgi rengi.
pub fn kur(ad: &str, exe: &str, renk: [u32; 4]) {
    println!("cargo:rerun-if-changed=build.rs");
    let cikti = PathBuf::from(env::var("OUT_DIR").unwrap());
    fs::write(cikti.join("logo.ico"), logo::ico(renk)).expect("simge yazılamadı");
    fs::write(cikti.join("simge64.rgba"), logo::simge(64, renk)).expect("simge yazılamadı");
    let surum = env::var("CARGO_PKG_VERSION").unwrap();
    // Türkçe harf \x ile yazılır; böylece dosyanın harf kodlaması sorun çıkarmaz.
    let ad = ad.chars().fold(String::from("L\""), |mut s, c| {
        if c.is_ascii() {
            s.push(c);
        } else {
            let _ = write!(s, "\\x{:04x}\" L\"", c as u32);
        }
        s
    }) + "\"";
    let rc = format!(
        "1 ICON \"logo.ico\"\n1 VERSIONINFO\nFILEVERSION {v},0\nPRODUCTVERSION {v},0\nFILEOS 0x40004\nFILETYPE 0x1\n{{\n BLOCK \"StringFileInfo\"\n {{\n  BLOCK \"041f04b0\"\n  {{\n   VALUE \"CompanyName\", \"Corseus\"\n   VALUE \"FileDescription\", {ad}\n   VALUE \"ProductName\", {ad}\n   VALUE \"OriginalFilename\", \"{exe}.exe\"\n   VALUE \"FileVersion\", \"{surum}\"\n   VALUE \"ProductVersion\", \"{surum}\"\n  }}\n }}\n BLOCK \"VarFileInfo\"\n {{\n  VALUE \"Translation\", 0x041f, 0x04b0\n }}\n}}\n",
        v = surum.replace('.', ",")
    );
    fs::write(cikti.join("kaynak.rc"), rc).expect("kaynak yazılamadı");
    // windres (simgeyi gömen araç) PATH'te aranır; başka yerdeyse MINGW_BIN ile gösterilir.
    let windres = env::var("MINGW_BIN").map_or_else(|_| "windres".into(), |b| format!("{b}/windres.exe"));
    let s = Command::new(windres).current_dir(&cikti).args(["kaynak.rc", "-O", "coff", "-o", "kaynak.o"]).status().expect("windres çalışmadı");
    assert!(s.success(), "simge gömülemedi");
    println!("cargo:rustc-link-arg-bins={}", cikti.join("kaynak.o").display());
}
