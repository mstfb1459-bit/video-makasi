//! Tablo dosyaları: Excel (xlsx, xls, xlsb, ods) ve CSV okur; Excel ve CSV yazar.

use calamine::{open_workbook_auto, Data, Reader};
use chrono::{Datelike, Duration, NaiveDate, NaiveDateTime, Timelike};
use std::{borrow::Cow, path::Path};

pub const SUZGEC: &str = "*.xlsx;*.xls;*.xlsm;*.xlsb;*.ods;*.csv;*.tsv;*.txt";
pub const UZANTILAR: [&str; 8] = ["xlsx", "xls", "xlsm", "xlsb", "ods", "csv", "tsv", "txt"];
/// Excel'in sayfa başına satır sınırı.
pub const EN_COK: usize = 1_048_576;

#[derive(Clone, Debug, PartialEq, Default)]
pub enum Huc {
    #[default]
    Bos,
    Yazi(String),
    Sayi(f64),
    /// Excel'in gün sayısı: tam kısmı gün, ondalığı saat.
    Tarih(f64),
    Mantik(bool),
}
impl Huc {
    pub fn bos(&self) -> bool {
        match self {
            Huc::Bos => true,
            Huc::Yazi(m) => m.chars().all(char::is_whitespace),
            _ => false,
        }
    }
    pub fn metin(&self) -> Cow<'_, str> {
        match self {
            Huc::Bos => "".into(),
            Huc::Yazi(m) => m.as_str().into(),
            Huc::Sayi(n) => sayi_yaz(*n).into(),
            Huc::Tarih(t) => tarih_yaz(*t).into(),
            Huc::Mantik(b) => if *b { crate::dil::iki("DOĞRU", "TRUE") } else { crate::dil::iki("YANLIŞ", "FALSE") }.into(),
        }
    }
}
#[derive(Clone, Debug, Default)]
pub struct Sayfa {
    pub ad: String,
    pub satirlar: Vec<Vec<Huc>>,
}
/// CSV'nin nasıl yazıldığı; aynı düzende geri yazılabilsin.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Csv {
    pub ayrac: char,
}

fn sayi_yaz(n: f64) -> String {
    // 0,1 + 0,2 gibi hesap artıkları görünmesin.
    let mut m = if n.abs() >= 1e15 || (n != 0.0 && n.abs() < 1e-9) { format!("{n:e}") } else { format!("{:.10}", n) };
    if m.contains('.') && !m.contains('e') {
        m.truncate(m.trim_end_matches('0').trim_end_matches('.').len());
    }
    if m == "-0" {
        m = "0".into();
    }
    if crate::dil::ingilizce() { m } else { m.replace('.', ",") }
}
pub fn gune(t: f64) -> Option<NaiveDateTime> {
    if !(0.0..2_958_466.0).contains(&t) {
        return None;
    }
    // Excel 1900'ü artık yıl sayar; Mart 1900 öncesi bir gün kayıktır.
    let k = if t < 60.0 { 31 } else { 30 };
    let b = NaiveDate::from_ymd_opt(1899, 12, k)?.and_hms_opt(0, 0, 0)?;
    Some(b + Duration::seconds((t * 86400.0).round() as i64))
}
pub fn gunden(g: NaiveDateTime) -> f64 {
    let b = NaiveDate::from_ymd_opt(1899, 12, 30).unwrap().and_hms_opt(0, 0, 0).unwrap();
    (g - b).num_seconds() as f64 / 86400.0
}
fn tarih_yaz(t: f64) -> String {
    let Some(g) = gune(t) else { return sayi_yaz(t) };
    let saat = if g.second() > 0 { format!("{:02}:{:02}:{:02}", g.hour(), g.minute(), g.second()) } else { format!("{:02}:{:02}", g.hour(), g.minute()) };
    if t < 1.0 {
        return saat;
    }
    let gun = if crate::dil::ingilizce() { format!("{}-{:02}-{:02}", g.year(), g.month(), g.day()) } else { format!("{:02}.{:02}.{}", g.day(), g.month(), g.year()) };
    if g.num_seconds_from_midnight() == 0 { gun } else { format!("{gun} {saat}") }
}

/// Yazıyla duran sayı: baştaki sıfırı ve 15 haneden uzunu (telefon, kimlik, kart) sayıya çevrilmez.
pub fn sayi_mi(m: &str, virgul: bool) -> Option<f64> {
    let m = m.trim();
    let (g, eksi) = m.strip_prefix('-').map_or((m, false), |g| (g, true));
    let (bin, on) = if virgul { ('.', ',') } else { (',', '.') };
    let (tam, kesir) = g.split_once(on).map_or((g, None), |x| (x.0, Some(x.1)));
    let rakam = |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit());
    let tam = if tam.contains(bin) {
        let p: Vec<&str> = tam.split(bin).collect();
        if p[0].is_empty() || p[0].len() > 3 || !p.iter().all(|x| rakam(x)) || p[1..].iter().any(|x| x.len() != 3) {
            return None;
        }
        p.concat()
    } else {
        tam.to_string()
    };
    if !rakam(&tam) || kesir.is_some_and(|k| !rakam(k)) || tam.len() + kesir.map_or(0, str::len) > 15 || (tam.len() > 1 && tam.starts_with('0')) {
        return None;
    }
    let n: f64 = format!("{tam}.{}", kesir.unwrap_or("0")).parse().ok()?;
    Some(if eksi { -n } else { n })
}

/// Küçük harf, Türkçe harfler sade: karşılaştırma için.
pub fn sade(m: &str) -> String {
    m.trim().chars().flat_map(char::to_lowercase).filter(|c| *c != '\u{307}').map(|c| match c { 'ı' => 'i', 'ş' => 's', 'ğ' => 'g', 'ü' => 'u', 'ö' => 'o', 'ç' => 'c', 'â' => 'a', 'î' => 'i', 'û' => 'u', c => c }).collect()
}
/// Türkçe ya da İngilizce ay adı (kısası da olur): 1..12.
pub fn ay_mi(m: &str) -> Option<u32> {
    const A: [[&str; 2]; 12] = [["ocak", "january"], ["subat", "february"], ["mart", "march"], ["nisan", "april"], ["mayis", "may"], ["haziran", "june"], ["temmuz", "july"], ["agustos", "august"], ["eylul", "september"], ["ekim", "october"], ["kasim", "november"], ["aralik", "december"]];
    let m = sade(m);
    let n = m.chars().count();
    A.iter().position(|a| a.iter().any(|a| *a == m || (n == 3 && a.starts_with(&m)) || (m == "sept" && a.starts_with(&m)))).map(|i| i as u32 + 1)
}
/// Yazıyla duran tarih. `ay_once`: 4/1/26 Nisan'ın 1'i mi. Gün 12'den büyükse sıra kendiliğinden anlaşılır.
pub fn tarih_mi(m: &str, ay_once: bool) -> Option<f64> {
    let m = m.trim();
    if m.len() < 6 || m.len() > 40 || !m.bytes().any(|b| b.is_ascii_digit()) {
        return None;
    }
    let (gun, saat) = match m.split_once('T').filter(|(g, _)| g.len() == 10 && g.is_ascii()) {
        Some(x) => (x.0, Some(x.1.trim_end_matches('Z'))),
        None => match m.rsplit_once(' ').filter(|(_, s)| s.contains(':')) {
            Some(x) => (x.0.trim_end().trim_end_matches(','), Some(x.1)),
            None => (m, None),
        },
    };
    let p: Vec<&str> = gun.split(|c: char| matches!(c, '.' | '/' | '-' | ' ' | ',')).filter(|p| !p.is_empty()).collect();
    if p.len() != 3 {
        return None;
    }
    let sayi = |s: &str| (s.len() <= 4 && s.bytes().all(|b| b.is_ascii_digit())).then(|| s.parse::<u32>().ok()).flatten();
    let (g, a, y) = if let Some(a) = ay_mi(p[1]) {
        (sayi(p[0])?, a, p[2])
    } else if let Some(a) = ay_mi(p[0]) {
        (sayi(p[1])?, a, p[2])
    } else {
        let (x, z) = (sayi(p[0])?, sayi(p[1])?);
        if p[0].len() == 4 {
            (sayi(p[2])?, z, p[0])
        } else if z > 12 || (ay_once && x <= 12) {
            (z, x, p[2])
        } else {
            (x, z, p[2])
        }
    };
    let yil = match (sayi(y)?, y.len()) {
        (y, 2) if y < 50 => 2000 + y,
        (y, 2) => 1900 + y,
        (y, 4) if (1900..2200).contains(&y) => y,
        _ => return None,
    };
    let (mut s, mut d, mut sn) = (0, 0, 0);
    if let Some(t) = saat {
        let mut p = t.split(':').map(|p| p.split('.').next().and_then(sayi));
        s = p.next()??;
        d = p.next()??;
        sn = p.next().unwrap_or(Some(0))?;
    }
    Some(gunden(NaiveDate::from_ymd_opt(yil as i32, a, g)?.and_hms_opt(s, d, sn)?))
}

/// Bilinmeyen düzendeki metni çözer (UTF-8, UTF-16, yoksa Windows'un Türkçe ya da Batı düzeni).
pub fn metne(b: &[u8]) -> String {
    use encoding_rs::*;
    if let Some((k, n)) = Encoding::for_bom(b) {
        return k.decode_without_bom_handling(&b[n..]).0.into_owned();
    }
    match std::str::from_utf8(b) {
        Ok(m) => m.into(),
        _ => if crate::dil::ingilizce() { WINDOWS_1252 } else { WINDOWS_1254 }.decode_without_bom_handling(b).0.into_owned(),
    }
}
fn ayrac_bul(m: &str) -> char {
    let mut en = (0, ';');
    for a in ['\t', ';', ',', '|'] {
        let l = csv_coz(m, a, 20);
        let n = l.iter().map(Vec::len).max().unwrap_or(0);
        // Her satırda aynı sayıda sütun veren ayraç doğrudur.
        let esit = l.iter().filter(|s| s.len() == n).count();
        let puan = if n < 2 { 0 } else { esit * 100 / l.len().max(1) * 100 + n.min(99) };
        if puan > en.0 {
            en = (puan, a);
        }
    }
    en.1
}
pub fn csv_coz(m: &str, ayrac: char, en_cok: usize) -> Vec<Vec<String>> {
    let (mut l, mut s, mut h) = (vec![], vec![], String::new());
    let mut i = m.chars().peekable();
    let mut tirnak = false;
    while let Some(c) = i.next() {
        if tirnak {
            match c {
                '"' if i.peek() == Some(&'"') => {
                    i.next();
                    h.push('"');
                }
                '"' => tirnak = false,
                _ => h.push(c),
            }
        } else if c == '"' && h.trim().is_empty() {
            h.clear();
            tirnak = true;
        } else if c == ayrac {
            s.push(std::mem::take(&mut h));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && i.peek() == Some(&'\n') {
                i.next();
            }
            s.push(std::mem::take(&mut h));
            l.push(std::mem::take(&mut s));
            if l.len() >= en_cok {
                return l;
            }
        } else {
            h.push(c);
        }
    }
    if !h.is_empty() || !s.is_empty() {
        s.push(h);
        l.push(s);
    }
    l
}

/// `sayiya`: CSV'deki sayılar sayıya çevrilsin (Excel'e yazılacaksa).
pub fn oku(yol: &Path, sayiya: bool) -> Result<(Vec<Sayfa>, Option<Csv>), String> {
    use crate::dil::iki;
    let u = crate::dosya::uzanti(yol);
    let ad = yol.file_stem().map(|a| a.to_string_lossy().into_owned()).unwrap_or_default();
    let okunmadi = || iki("okunamadı", "couldn't be read").to_string();
    if matches!(u.as_str(), "csv" | "tsv" | "txt") {
        let b = std::fs::read(yol).map_err(|_| okunmadi())?;
        let mut m = metne(&b);
        let mut ayrac = None;
        // Excel'in ilk satıra yazabildiği "sep=;" satırı
        if let Some(a) = m.strip_prefix("sep=").and_then(|k| k.chars().next()) {
            ayrac = Some(a);
            m = m.split_once('\n').map_or(String::new(), |x| x.1.into());
        }
        let ayrac = ayrac.unwrap_or_else(|| ayrac_bul(&m));
        let virgul = ayrac == ';' || (ayrac == '\t' && !crate::dil::ingilizce());
        let satirlar = csv_coz(&m, ayrac, usize::MAX)
            .into_iter()
            .map(|s| {
                s.into_iter()
                    .map(|h| match (h.is_empty(), sayiya.then(|| sayi_mi(&h, virgul)).flatten()) {
                        (true, _) => Huc::Bos,
                        (_, Some(n)) => Huc::Sayi(n),
                        _ => Huc::Yazi(h),
                    })
                    .collect()
            })
            .collect();
        return Ok((vec![Sayfa { ad, satirlar }], Some(Csv { ayrac })));
    }
    let mut k = open_workbook_auto(yol).map_err(|e| {
        let m = e.to_string().to_lowercase();
        if m.contains("password") || m.contains("encrypt") { iki("parolalı", "is password protected").into() } else { okunmadi() }
    })?;
    let mut l = vec![];
    for ad in k.sheet_names().to_vec() {
        let Ok(r) = k.worksheet_range(&ad) else { continue };
        let satirlar: Vec<Vec<Huc>> = r
            .rows()
            .map(|s| {
                s.iter()
                    .map(|h| match h {
                        Data::Empty => Huc::Bos,
                        Data::String(m) if m.is_empty() => Huc::Bos,
                        Data::String(m) => Huc::Yazi(m.clone()),
                        Data::Int(n) => Huc::Sayi(*n as f64),
                        Data::Float(n) => Huc::Sayi(*n),
                        Data::Bool(b) => Huc::Mantik(*b),
                        // 1904'ten sayan eski Mac dosyaları da doğru güne düşer.
                        Data::DateTime(t) if t.is_datetime() => Huc::Tarih(if t.as_f64() < 1.0 { t.as_f64() } else { t.as_datetime().map_or(t.as_f64(), gunden) }),
                        Data::DateTime(t) => Huc::Sayi(t.as_f64()),
                        Data::DateTimeIso(m) => NaiveDateTime::parse_from_str(m, "%Y-%m-%dT%H:%M:%S").ok().or_else(|| NaiveDate::parse_from_str(m, "%Y-%m-%d").ok()?.and_hms_opt(0, 0, 0)).map_or_else(|| Huc::Yazi(m.clone()), |g| Huc::Tarih(gunden(g))),
                        Data::Error(e) => Huc::Yazi(e.to_string()),
                        h => Huc::Yazi(h.to_string()),
                    })
                    .collect()
            })
            .collect();
        l.push(Sayfa { ad, satirlar });
    }
    if l.is_empty() { Err(okunmadi()) } else { Ok((l, None)) }
}

/// Tek sayfalık Excel dosyası; `baslikli` ise ilk satır başlıktır (koyu, donuk, süzgeçli).
pub fn xlsx(sayfa_adi: &str, l: &[Vec<Huc>], baslikli: bool, dur: &dyn Fn() -> bool) -> Result<Vec<u8>, String> {
    use rust_xlsxwriter::{Format, Workbook};
    let h = |e: rust_xlsxwriter::XlsxError| e.to_string();
    let mut k = Workbook::new();
    let g = crate::dil::iki("dd.mm.yyyy", "yyyy-mm-dd");
    let (gun, saat, gs, koyu) = (Format::new().set_num_format(g), Format::new().set_num_format("hh:mm"), Format::new().set_num_format(format!("{g} hh:mm")), Format::new().set_bold());
    let s = k.add_worksheet();
    let ad: String = sayfa_adi.chars().filter(|c| !"[]:*?/\\'".contains(*c)).take(31).collect();
    s.set_name(if ad.trim().is_empty() { "Tablo" } else { ad.trim() }).map_err(h)?;
    let sutun = l.iter().map(Vec::len).max().unwrap_or(0);
    let mut en = vec![6usize; sutun];
    for (i, r) in l.iter().enumerate() {
        if i % 512 == 0 && dur() {
            return Err(String::new());
        }
        let y = i as u32;
        for (j, c) in r.iter().enumerate() {
            let x = j as u16;
            if i < 400 && !c.bos() {
                en[j] = en[j].max(c.metin().chars().count().min(60) + if baslikli && i == 0 { 4 } else { 1 });
            }
            match c {
                Huc::Bos => continue,
                Huc::Yazi(m) if baslikli && i == 0 => s.write_string_with_format(y, x, m, &koyu),
                // Excel bir hücrede en çok 32767 harf tutar.
                Huc::Yazi(m) => s.write_string(y, x, if m.len() > 32767 { m.chars().take(32767).collect::<String>() } else { m.clone() }),
                Huc::Sayi(n) => s.write_number(y, x, *n),
                Huc::Tarih(t) => s.write_number_with_format(y, x, *t, if *t < 1.0 { &saat } else if t.fract() == 0.0 { &gun } else { &gs }),
                Huc::Mantik(b) => s.write_boolean(y, x, *b),
            }
            .map_err(h)?;
        }
    }
    for (j, e) in en.iter().enumerate() {
        s.set_column_width(j as u16, *e as f64).map_err(h)?;
    }
    if baslikli && l.len() > 1 && sutun > 0 {
        s.set_freeze_panes(1, 0).map_err(h)?;
        s.autofilter(0, 0, l.len() as u32 - 1, sutun as u16 - 1).map_err(h)?;
    }
    k.save_to_buffer().map_err(h)
}
/// Excel'in de doğru açtığı CSV (UTF-8 imli).
pub fn csv(l: &[Vec<Huc>], c: Csv) -> String {
    let mut m = String::from("\u{feff}");
    for s in l {
        for (i, h) in s.iter().enumerate() {
            if i > 0 {
                m.push(c.ayrac);
            }
            let x = h.metin();
            if x.contains([c.ayrac, '"', '\n', '\r']) {
                m += &format!("\"{}\"", x.replace('"', "\"\""));
            } else {
                m += &x;
            }
        }
        m += "\r\n";
    }
    m
}

#[cfg(test)]
mod test {
    use super::*;
    #[test]
    fn sayilar() {
        for (m, v, s) in [("1.250,50", true, Some(1250.5)), ("1250.5", false, Some(1250.5)), ("0555", true, None), ("0,5", true, Some(0.5)), ("-3", true, Some(-3.0)), ("1.25", true, None), ("12345678901234567", true, None), ("", true, None), ("1a", true, None), ("1,250", false, Some(1250.0))] {
            assert_eq!(sayi_mi(m, v), s, "{m}");
        }
    }
    #[test]
    fn csv_gidis_donus() {
        let l = csv_coz("ad;not\r\n\"a;b\";\"iki\nsatır \"\"x\"\"\"\r\nson;", ';', usize::MAX);
        assert_eq!(l, vec![vec!["ad", "not"], vec!["a;b", "iki\nsatır \"x\""], vec!["son", ""]]);
        assert_eq!(ayrac_bul("a,b;c,d;e\n1,2;3,4;5\n9;8,1;7\n"), ';');
        assert_eq!(ayrac_bul("ad,yaş\nAli,3\n"), ',');
        let h: Vec<Vec<Huc>> = l.into_iter().map(|s| s.into_iter().map(Huc::Yazi).collect()).collect();
        assert_eq!(csv(&h, Csv { ayrac: ';' }), "\u{feff}ad;not\r\n\"a;b\";\"iki\nsatır \"\"x\"\"\"\r\nson;\r\n");
    }
    #[test]
    fn tarihler() {
        let g = |m: &str, a: bool| tarih_mi(m, a).map(|t| tarih_yaz(t));
        for m in ["03.01.2026", "3.1.26", "3/1/2026", "2026-01-03", "3 Ocak 2026", "3 oca 26", "Jan 3, 2026", "3-Jan-26", "2026-01-03T00:00:00Z"] {
            assert_eq!(g(m, false).as_deref(), Some("03.01.2026"), "{m}");
        }
        assert_eq!(g("1/3/26", true).as_deref(), Some("03.01.2026"));
        assert_eq!(g("1/23/26", false).as_deref(), Some("23.01.2026"));
        assert_eq!(g("3.1.2026 14:05", false).as_deref(), Some("03.01.2026 14:05"));
        for m in ["31.02.2026", "0555 010 20", "1.250.000", "12-34-56-78", "Ocak", "3 elma 2026", "192.168.1", "10:30", "05.55.0102"] {
            assert_eq!(g(m, false), None, "{m}");
        }
    }
    #[test]
    fn excel_gidis_donus() {
        let l = vec![vec![Huc::Yazi("Ad".into()), Huc::Yazi("Gün".into()), Huc::Yazi("Tutar".into())], vec![Huc::Yazi("Ayşe".into()), Huc::Tarih(46025.0), Huc::Sayi(12.5)], vec![Huc::Bos, Huc::Tarih(46025.5), Huc::Mantik(true)]];
        let y = std::env::temp_dir().join("tablo-sinama.xlsx");
        std::fs::write(&y, xlsx("Ocak/Şubat", &l, true, &|| false).unwrap()).unwrap();
        let (o, c) = oku(&y, true).unwrap();
        assert!(c.is_none() && o[0].ad == "OcakŞubat");
        assert_eq!(o[0].satirlar, l);
        assert_eq!(Huc::Tarih(46025.0).metin(), "03.01.2026");
        assert_eq!(gunden(gune(46025.25).unwrap()), 46025.25);
        std::fs::remove_file(y).unwrap();
    }
}