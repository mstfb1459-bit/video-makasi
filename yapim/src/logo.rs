//! Labirent küp simgesi; her program kendi üç rengini verir (üst, sol, sağ, çizgi).

type N = (f32, f32);

/// Çizim alanı 34 x 36; küpün ortası (17, 18).
const YUZ: [[N; 4]; 3] = [
    [(17.0, 1.0), (32.0, 9.5), (17.0, 18.0), (2.0, 9.5)],
    [(2.0, 9.5), (17.0, 18.0), (17.0, 35.0), (2.0, 26.5)],
    [(32.0, 9.5), (17.0, 18.0), (17.0, 35.0), (32.0, 26.5)],
];
const COGU: [&[N]; 3] = [
    &[(8.0, 9.5), (17.0, 4.4), (26.0, 9.5), (17.0, 14.6), (12.5, 12.1), (17.0, 9.5)],
    &[(5.0, 14.5), (5.0, 25.0), (14.0, 30.1), (14.0, 19.8), (9.0, 17.0), (9.0, 23.2), (11.5, 24.6)],
    &[(29.0, 14.5), (29.0, 25.0), (20.0, 30.1), (20.0, 19.8), (25.0, 17.0), (25.0, 23.2), (22.5, 24.6)],
];
/// Küçük boyda çizgiler birbirine girmesin diye tek kıvrımlı sade hâli.
const AZI: [&[N]; 3] = [
    &[(8.5, 9.5), (17.0, 4.7), (25.5, 9.5), (17.0, 14.3)],
    &[(6.0, 15.5), (6.0, 25.2), (13.0, 29.2), (13.0, 20.0)],
    &[(28.0, 15.5), (28.0, 25.2), (21.0, 29.2), (21.0, 20.0)],
];
pub type Renkler = [u32; 4];

fn icinde(k: &[N; 4], (x, y): N) -> bool {
    let (mut arti, mut eksi) = (false, false);
    for i in 0..4 {
        let (a, b) = (k[i], k[(i + 1) % 4]);
        let c = (b.0 - a.0) * (y - a.1) - (b.1 - a.1) * (x - a.0);
        arti |= c > 0.0;
        eksi |= c < 0.0;
    }
    !(arti && eksi)
}

fn cizgide(c: &[N], (x, y): N, yari: f32) -> bool {
    (1..c.len()).any(|i| {
        let (a, b) = (c[i - 1], c[i]);
        let (dx, dy) = (b.0 - a.0, b.1 - a.1);
        let t = ((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy);
        // Uçlar düz biter, köşeler yuvarlak birleşir.
        if (i == 1 && t < 0.0) || (i == c.len() - 1 && t > 1.0) {
            return false;
        }
        let t = t.clamp(0.0, 1.0);
        (a.0 + dx * t - x).hypot(a.1 + dy * t - y) <= yari
    })
}

/// Saydam zeminde kare RGBA; kenarlar 6x6 örnekle yumuşar.
pub fn simge(boy: usize, r: Renkler) -> Vec<u8> {
    const O: usize = 6;
    let olcek = 35.0 / boy as f32;
    let (cizgi, yari) = if boy < 30 { (&AZI, 1.15) } else { (&COGU, 0.85) };
    let r = r.map(|c| [(c >> 16) as u8, (c >> 8) as u8, c as u8]);
    let mut cikti = Vec::with_capacity(boy * boy * 4);
    for y in 0..boy {
        for x in 0..boy {
            let (mut t, mut a) = ([0u32; 3], 0u32);
            for i in 0..O * O {
                let n = |v: usize, k: usize, orta: f32| (v as f32 + (k as f32 + 0.5) / O as f32 - boy as f32 * 0.5) * olcek + orta;
                let p = (n(x, i % O, 17.0), n(y, i / O, 18.0));
                let Some(yuz) = YUZ.iter().position(|k| icinde(k, p)) else { continue };
                let renk = if cizgi.iter().any(|c| cizgide(c, p, yari)) { &r[3] } else { &r[yuz] };
                a += 1;
                for c in 0..3 {
                    t[c] += renk[c] as u32;
                }
            }
            cikti.extend(t.map(|c| c.checked_div(a).unwrap_or(0) as u8));
            cikti.push((a * 255 / (O * O) as u32) as u8);
        }
    }
    cikti
}
/// Çok boylu .ico dosyası (32 bit, sıkıştırmasız).
pub fn ico(r: Renkler) -> Vec<u8> {
    let boylar = [16usize, 20, 24, 32, 40, 48, 64, 128, 256];
    let mut bas = vec![0u8, 0, 1, 0, boylar.len() as u8, 0];
    let mut govde: Vec<u8> = Vec::new();
    for b in boylar {
        let px = simge(b, r);
        let maske = b.div_ceil(32) * 4 * b;
        let uzun = 40 + b * b * 4 + maske;
        let kenar = if b == 256 { 0 } else { b as u8 };
        bas.extend([kenar, kenar, 0, 0, 1, 0, 32, 0]);
        bas.extend((uzun as u32).to_le_bytes());
        bas.extend(((6 + 16 * boylar.len() + govde.len()) as u32).to_le_bytes());
        govde.extend(40u32.to_le_bytes());
        govde.extend((b as u32).to_le_bytes());
        govde.extend((b as u32 * 2).to_le_bytes());
        govde.extend([1, 0, 32, 0]);
        govde.extend([0u8; 24]);
        for y in (0..b).rev() {
            for x in 0..b {
                let i = (y * b + x) * 4;
                govde.extend([px[i + 2], px[i + 1], px[i], px[i + 3]]);
            }
        }
        govde.extend(std::iter::repeat_n(0u8, maske));
    }
    bas.extend(govde);
    bas
}
