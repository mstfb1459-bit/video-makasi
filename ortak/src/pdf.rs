//! PDF sayfalarını Windows'un kendi çizicisiyle resme çevirir. Arka plan iş parçacığında kullanılır.
use image::RgbaImage;
use std::path::Path;
use windows::{
    core::{GUID, HSTRING},
    Data::Pdf::{PdfDocument, PdfPageRenderOptions},
    Storage::{
        FileAccessMode,
        Streams::{DataReader, DataWriter, IRandomAccessStream, InMemoryRandomAccessStream},
    },
    Win32::System::WinRT::{CreateRandomAccessStreamOnFile, RoInitialize, RO_INIT_MULTITHREADED},
};

const BMP: GUID = GUID::from_u128(0x69be8bb4_d66d_47c8_865a_ed1589433782);

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Hata {
    /// Parola gerekiyor ya da yanlış.
    Parola,
    Acilmadi,
}
pub struct Belge(PdfDocument);

/// Her iş parçacığı başında bir kez.
pub fn hazirla() {
    unsafe {
        let _ = RoInitialize(RO_INIT_MULTITHREADED);
    }
}
impl Belge {
    pub fn ac(yol: &Path, parola: &str) -> Result<Belge, Hata> {
        let a: IRandomAccessStream = unsafe { CreateRandomAccessStreamOnFile(&HSTRING::from(yol), FileAccessMode::Read.0 as u32) }.map_err(|_| Hata::Acilmadi)?;
        Self::akistan(&a, parola)
    }
    pub fn bellekten(b: &[u8]) -> Result<Belge, Hata> {
        let f = || -> windows::core::Result<IRandomAccessStream> {
            let a = InMemoryRandomAccessStream::new()?;
            let y = DataWriter::CreateDataWriter(&a)?;
            y.WriteBytes(b)?;
            y.StoreAsync()?.join()?;
            y.DetachStream()?;
            a.Seek(0)?;
            windows::core::Interface::cast(&a)
        };
        Self::akistan(&f().map_err(|_| Hata::Acilmadi)?, "")
    }
    fn akistan(a: &IRandomAccessStream, parola: &str) -> Result<Belge, Hata> {
        let r = if parola.is_empty() { PdfDocument::LoadFromStreamAsync(a) } else { PdfDocument::LoadFromStreamWithPasswordAsync(a, &HSTRING::from(parola)) };
        match r.and_then(|i| i.join()) {
            Ok(d) => Ok(Belge(d)),
            // ERROR_WRONG_PASSWORD
            Err(e) if e.code().0 as u32 == 0x8007_052B => Err(Hata::Parola),
            Err(_) => Err(Hata::Acilmadi),
        }
    }
    pub fn sayfa(&self) -> u32 {
        self.0.PageCount().unwrap_or(0)
    }
    /// Sayfanın ekrandaki eni ve boyu (1/96 inç).
    pub fn olcu(&self, no: u32) -> (f32, f32) {
        self.0.GetPage(no).and_then(|s| s.Size()).map_or((794.0, 1123.0), |o| (o.Width.max(1.0), o.Height.max(1.0)))
    }
    pub fn ciz(&self, no: u32, en: u32) -> Option<RgbaImage> {
        let f = || -> windows::core::Result<Vec<u8>> {
            let s = self.0.GetPage(no)?;
            let o = s.Size()?;
            let a = InMemoryRandomAccessStream::new()?;
            let t = PdfPageRenderOptions::new()?;
            t.SetDestinationWidth(en)?;
            t.SetDestinationHeight(((en as f32 * o.Height / o.Width.max(1.0)) as u32).clamp(1, 12000))?;
            t.SetIsIgnoringHighContrast(true)?;
            t.SetBitmapEncoderId(BMP)?;
            s.RenderWithOptionsToStreamAsync(&a, &t)?.join()?;
            let n = a.Size()? as u32;
            a.Seek(0)?;
            let r = DataReader::CreateDataReader(&a)?;
            r.LoadAsync(n)?.join()?;
            let mut b = vec![0u8; n as usize];
            r.ReadBytes(&mut b)?;
            Ok(b)
        };
        let mut r = image::load_from_memory_with_format(&f().ok()?, image::ImageFormat::Bmp).ok()?.to_rgba8();
        r.pixels_mut().for_each(|p| p[3] = 255);
        Some(r)
    }
}