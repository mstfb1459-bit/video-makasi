//! Video yazma: Windows'un H.264 ve AAC kodlayıcılarıyla MP4 ve M4A.
use crate::{
    depo::Pay,
    film::{hazirla, KareOkur, SesOkur},
};
use std::path::Path;
use windows::{
    core::{Result, HSTRING},
    Win32::Media::MediaFoundation::*,
};

#[derive(Clone, Copy, Debug)]
pub struct Goruntu {
    /// Çift sayılar.
    pub en: u32,
    pub boy: u32,
    pub fps: f64,
    /// Saniyedeki bit.
    pub hiz: u32,
}
pub struct Yazar {
    w: IMFSinkWriter,
    g: u32,
    s: u32,
    ses_hiz: u32,
}
/// Kodlayıcının başa eklediği sessizlik (örnek): o kadar ses baştan atılır.
const GECIKME: usize = 0;

impl Yazar {
    pub fn ac(cik: &Path, goruntu: Option<Goruntu>, ses_hiz: Option<u32>) -> Result<Self> {
        hazirla();
        unsafe {
            let mut a = None;
            MFCreateAttributes(&mut a, 2)?;
            let a = a.unwrap();
            a.SetGUID(&MF_TRANSCODE_CONTAINERTYPE, &MFTranscodeContainerType_MPEG4)?;
            let w = MFCreateSinkWriterFromURL(&HSTRING::from(cik), None, &a)?;
            let mut o = Self { w, g: 0, s: 0, ses_hiz: ses_hiz.unwrap_or(0) };
            if let Some(g) = goruntu {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
                t.SetUINT64(&MF_MT_FRAME_SIZE, (g.en as u64) << 32 | g.boy as u64)?;
                t.SetUINT64(&MF_MT_FRAME_RATE, ((g.fps * 1000.0).round() as u64) << 32 | 1000)?;
                t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, 1 << 32 | 1)?;
                t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
                t.SetUINT32(&MF_MT_YUV_MATRIX, if g.boy >= 720 { 1 } else { 2 })?;
                t.SetUINT32(&MF_MT_VIDEO_NOMINAL_RANGE, 2)?;
                let girdi = MFCreateMediaType()?;
                t.CopyAllItems(&girdi)?;
                t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_H264)?;
                t.SetUINT32(&MF_MT_AVG_BITRATE, g.hiz)?;
                t.SetUINT32(&MF_MT_MPEG2_PROFILE, 100)?;
                girdi.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
                girdi.SetUINT32(&MF_MT_DEFAULT_STRIDE, g.en)?;
                o.g = o.w.AddStream(&t)?;
                // Geriye bakan kareler dosyayı bir kare geciktirir; kapalı.
                let mut p = None;
                MFCreateAttributes(&mut p, 1)?;
                let p = p.unwrap();
                p.SetUINT32(&CODECAPI_AVEncMPVDefaultBPictureCount, 0)?;
                o.w.SetInputMediaType(o.g, &girdi, &p)?;
            }
            if let Some(h) = ses_hiz {
                let t = MFCreateMediaType()?;
                t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Audio)?;
                t.SetUINT32(&MF_MT_AUDIO_SAMPLES_PER_SECOND, h)?;
                t.SetUINT32(&MF_MT_AUDIO_NUM_CHANNELS, 2)?;
                t.SetUINT32(&MF_MT_AUDIO_BITS_PER_SAMPLE, 16)?;
                let girdi = MFCreateMediaType()?;
                t.CopyAllItems(&girdi)?;
                t.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_AAC)?;
                t.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, 24000)?;
                girdi.SetGUID(&MF_MT_SUBTYPE, &MFAudioFormat_PCM)?;
                girdi.SetUINT32(&MF_MT_AUDIO_BLOCK_ALIGNMENT, 4)?;
                girdi.SetUINT32(&MF_MT_AUDIO_AVG_BYTES_PER_SECOND, h * 4)?;
                o.s = o.w.AddStream(&t)?;
                o.w.SetInputMediaType(o.s, &girdi, None)?;
            }
            o.w.BeginWriting()?;
            Ok(o)
        }
    }
    fn yolla(&self, akis: u32, v: &[u8], t: f64, sure: f64) -> Result<()> {
        unsafe {
            let b = MFCreateMemoryBuffer(v.len() as u32)?;
            let mut p = std::ptr::null_mut();
            b.Lock(&mut p, None, None)?;
            std::ptr::copy_nonoverlapping(v.as_ptr(), p, v.len());
            b.Unlock()?;
            b.SetCurrentLength(v.len() as u32)?;
            let s = MFCreateSample()?;
            s.AddBuffer(&b)?;
            s.SetSampleTime((t * 1e7).round() as i64)?;
            s.SetSampleDuration((sure * 1e7).round() as i64)?;
            self.w.WriteSample(akis, &s)
        }
    }
    pub fn kare(&self, nv12: &[u8], t: f64, sure: f64) -> Result<()> {
        self.yolla(self.g, nv12, t, sure)
    }
    /// İki kanallı ses; `n`: baştan bu yana yollanan örnek sayısı.
    pub fn ses(&self, v: &[i16], n: usize) -> Result<()> {
        let b: Vec<u8> = v.iter().flat_map(|x| x.to_le_bytes()).collect();
        let h = self.ses_hiz as f64;
        self.yolla(self.s, &b, n as f64 / h, v.len() as f64 / 2.0 / h)
    }
    pub fn bitir(self) -> Result<()> {
        unsafe { self.w.Finalize() }
    }
}

pub struct Parca<'a> {
    pub yol: &'a Path,
    pub bas: f64,
    pub son: f64,
}
/// Parçaları uç uca yeniden kodlar. `don`: ek çeyrek tur.
pub fn kodla(l: &[Parca], goruntu: Option<Goruntu>, ses: bool, don: u32, cik: &Path, pay: &Pay) -> std::result::Result<(), String> {
    let e = |e: windows::core::Error| e.message();
    let mut sesler: Vec<Option<SesOkur>> = vec![];
    let ses_hiz = if ses { l.iter().find_map(|p| SesOkur::ac(p.yol, 48000)).map(|s| if s.hiz() == 44100 { 44100 } else { 48000 }) } else { None };
    if goruntu.is_none() && ses_hiz.is_none() {
        return Err("ses yok".into());
    }
    // Aynı dosyanın parçaları tek okuyucuyu paylaşır.
    let dosya: Vec<usize> = l.iter().map(|p| l.iter().position(|q| q.yol == p.yol).unwrap()).collect();
    for (i, p) in l.iter().enumerate() {
        sesler.push(ses_hiz.filter(|_| dosya[i] == i).and_then(|h| SesOkur::ac(p.yol, h)));
    }
    let w = Yazar::ac(cik, goruntu, ses_hiz).map_err(e)?;
    let toplam: f64 = l.iter().map(|p| p.son - p.bas).sum();
    pay.toplam((toplam * 1000.0) as u64);
    let mut okur: Option<(usize, KareOkur)> = None;
    let (mut t0, mut kare, mut ornek, mut atilan) = (0.0f64, 0u64, 0usize, 0usize);
    let mut son_kare: Vec<u8> = vec![];
    let mut v = vec![];
    for (i, p) in l.iter().enumerate() {
        let t1 = t0 + (p.son - p.bas);
        let d = dosya[i];
        if let Some(s) = &mut sesler[d] {
            s.git(p.bas);
        }
        let mut ses_yaz = |bas: f64, sure: f64, ornek: &mut usize| -> Result<()> {
            let Some(h) = ses_hiz else { return Ok(()) };
            let hedef = ((bas + sure) * h as f64).round() as usize;
            let n = hedef.saturating_sub(*ornek + atilan);
            v.clear();
            match &mut sesler[d] {
                Some(s) => s.al(n, &mut v),
                None => v.resize(n * 2, 0),
            }
            let at = GECIKME.saturating_sub(atilan).min(n);
            atilan += at;
            if n > at {
                w.ses(&v[at * 2..], *ornek)?;
                *ornek += n - at;
            }
            Ok(())
        };
        if let Some(g) = goruntu {
            if okur.as_ref().is_none_or(|o| o.0 != d) {
                okur = Some((d, KareOkur::ac(p.yol).ok_or("açılmadı")?));
            }
            let o = &mut okur.as_mut().unwrap().1;
            loop {
                let t = kare as f64 / g.fps;
                if t >= t1 - 0.25 / g.fps {
                    break;
                }
                let once = o.zaman();
                if o.kare((p.bas + t - t0).max(0.0)) && (o.zaman() != once || son_kare.is_empty()) || kare == 0 {
                    son_kare = o.nv12([g.en, g.boy], don).ok_or("kare")?;
                }
                w.kare(&son_kare, t, 1.0 / g.fps).map_err(e)?;
                ses_yaz(t0, (t + 1.0 / g.fps).min(t1) - t0, &mut ornek).map_err(e)?;
                kare += 1;
                pay.yapilan.store((t * 1000.0) as u64, std::sync::atomic::Ordering::Relaxed);
                if pay.durdu() {
                    return Err("durdu".into());
                }
            }
            // Yeni parçanın ilk karesi eskisiyle aynı ana denk gelse de yeniden alınır.
            son_kare.clear();
        }
        let mut t = t0;
        while t < t1 {
            let n = (t1 - t).min(0.5);
            ses_yaz(t, n, &mut ornek).map_err(e)?;
            t += n;
            if goruntu.is_none() {
                pay.yapilan.store((t * 1000.0) as u64, std::sync::atomic::Ordering::Relaxed);
            }
            if pay.durdu() {
                return Err("durdu".into());
            }
        }
        t0 = t1;
    }
    w.bitir().map_err(e)
}