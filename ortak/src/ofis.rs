//! Word (docx) dosyası ve sıkıştırmasız zip yazma. Ek kütüphane istemez.

const fn crc_tablo() -> [u32; 256] {
    let mut t = [0; 256];
    let mut i = 0;
    while i < 256 {
        let (mut c, mut j) = (i as u32, 0);
        while j < 8 {
            c = if c & 1 == 1 { 0xEDB8_8320 ^ (c >> 1) } else { c >> 1 };
            j += 1;
        }
        t[i] = c;
        i += 1;
    }
    t
}
static CRC: [u32; 256] = crc_tablo();
pub fn crc32(v: &[u8]) -> u32 {
    !v.iter().fold(!0, |c, b| CRC[((c ^ *b as u32) & 255) as usize] ^ (c >> 8))
}

/// Dosyaları sıkıştırmadan tek zip yapar (ad, içerik).
pub fn zip(l: &[(&str, &[u8])]) -> Vec<u8> {
    let (mut v, mut son) = (Vec::new(), Vec::new());
    for (ad, d) in l {
        let yer = v.len() as u32;
        // sürüm 20, UTF-8 ad, sıkıştırma yok, 1 Ocak 1980
        let mut b = Vec::new();
        for x in [20u16, 0x800, 0, 0, 0x21] {
            b.extend(x.to_le_bytes());
        }
        for x in [crc32(d), d.len() as u32, d.len() as u32] {
            b.extend(x.to_le_bytes());
        }
        b.extend((ad.len() as u16).to_le_bytes());
        b.extend([0; 2]);
        v.extend(b"PK\x03\x04");
        v.extend(&b);
        v.extend(ad.as_bytes());
        v.extend(*d);
        son.extend(b"PK\x01\x02\x14\x00");
        son.extend(&b);
        son.extend([0; 10]);
        son.extend(yer.to_le_bytes());
        son.extend(ad.as_bytes());
    }
    let yer = v.len() as u32;
    v.extend(&son);
    v.extend(b"PK\x05\x06\0\0\0\0");
    v.extend((l.len() as u16).to_le_bytes());
    v.extend((l.len() as u16).to_le_bytes());
    v.extend((son.len() as u32).to_le_bytes());
    v.extend(yer.to_le_bytes());
    v.extend([0; 2]);
    v
}

pub fn xml(m: &str) -> String {
    let mut s = String::with_capacity(m.len() + 8);
    for c in m.chars() {
        match c {
            '&' => s.push_str("&amp;"),
            '<' => s.push_str("&lt;"),
            '>' => s.push_str("&gt;"),
            '"' => s.push_str("&quot;"),
            c if c < ' ' && c != '\t' && c != '\n' => {}
            c => s.push(c),
        }
    }
    s
}

#[derive(Clone, Copy, PartialEq)]
pub enum Hiza {
    Sol,
    Orta,
    Sag,
    /// İlk satırı içeriden, iki yana yaslı.
    Paragraf,
}
pub struct Satir {
    pub metin: String,
    pub hiza: Hiza,
    pub kalin: bool,
}

/// A4, 2,5 cm kenar, Times New Roman 12 punto.
pub fn docx(l: &[Satir]) -> Vec<u8> {
    let mut g = String::new();
    for s in l {
        let p = match s.hiza {
            Hiza::Sol => "",
            Hiza::Orta => "<w:jc w:val=\"center\"/>",
            Hiza::Sag => "<w:jc w:val=\"right\"/>",
            Hiza::Paragraf => "<w:ind w:firstLine=\"709\"/><w:jc w:val=\"both\"/>",
        };
        let k = if s.kalin { "<w:b/>" } else { "" };
        g += &format!("<w:p><w:pPr><w:spacing w:after=\"80\" w:line=\"300\" w:lineRule=\"auto\"/>{p}</w:pPr><w:r><w:rPr><w:rFonts w:ascii=\"Times New Roman\" w:hAnsi=\"Times New Roman\" w:cs=\"Times New Roman\"/>{k}<w:sz w:val=\"24\"/></w:rPr><w:t xml:space=\"preserve\">{}</w:t></w:r></w:p>", xml(&s.metin));
    }
    const B: &str = "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n";
    let belge = format!("{B}<w:document xmlns:w=\"http://schemas.openxmlformats.org/wordprocessingml/2006/main\"><w:body>{g}<w:sectPr><w:pgSz w:w=\"11906\" w:h=\"16838\"/><w:pgMar w:top=\"1417\" w:right=\"1417\" w:bottom=\"1417\" w:left=\"1417\" w:header=\"708\" w:footer=\"708\" w:gutter=\"0\"/></w:sectPr></w:body></w:document>");
    let tur = format!("{B}<Types xmlns=\"http://schemas.openxmlformats.org/package/2006/content-types\"><Default Extension=\"rels\" ContentType=\"application/vnd.openxmlformats-package.relationships+xml\"/><Default Extension=\"xml\" ContentType=\"application/xml\"/><Override PartName=\"/word/document.xml\" ContentType=\"application/vnd.openxmlformats-officedocument.wordprocessingml.document.main+xml\"/></Types>");
    let bag = format!("{B}<Relationships xmlns=\"http://schemas.openxmlformats.org/package/2006/relationships\"><Relationship Id=\"rId1\" Type=\"http://schemas.openxmlformats.org/officeDocument/2006/relationships/officeDocument\" Target=\"word/document.xml\"/></Relationships>");
    zip(&[("[Content_Types].xml", tur.as_bytes()), ("_rels/.rels", bag.as_bytes()), ("word/document.xml", belge.as_bytes())])
}

#[cfg(test)]
mod dene {
    #[test]
    fn crc() {
        assert_eq!(super::crc32(b"123456789"), 0xCBF43926);
    }
}
