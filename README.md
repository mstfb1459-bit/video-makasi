# Video Makası / Video Cutter

[English below](#english)

**Program:** `indir\VideoMakasi-Setup.exe` (kurulum / installer) · `indir\VideoMakasi.exe` (kurmadan çalışır / no install needed) · Windows 10/11

![Video Makası](resimler/ana-tr.png)

Videoyu aç, çizgiyi istediğin yere götür, böl ve istemediğin parçayı at. Kayıpsız kesim görüntüyü yeniden işlemez, aynen kopyalar; bu yüzden hem hızlıdır hem kalite düşmez. Ücretsiz ve açık kaynaktır, Rust ile yazıldı, MIT lisanslıdır. Türkçe ve İngilizce kullanılır.

Yapan: Claude Opus 5.6 (programı tasarlayıp yazdı, gerçek ekranda denedi).

- Başını, sonunu ya da ortasını atarsın
- Attığın parça şeritte soluk kalır, istersen geri getirirsin
- Birden çok videoyu tek videoda birleştirir
- Parçaların yerini sürükleyerek değiştirirsin
- Her parçayı ayrı dosya olarak kaydeder
- Yalnız sesi ayrı dosyaya çıkarır
- Yan duran videoyu çevirir, sesini kapatır
- Asıl videona dokunmaz, sonuç ayrı dosyadır
- Renkleri sen seçersin: hazır paletler, istediğin ana renk ve zemin

| Videoyu çevirme | İngilizce |
|---|---|
| ![Videoyu çevirme](resimler/don-tr.png) | ![İngilizce](resimler/ana-en.png) |

## Bilmen iyi olur

- Kayıpsız kesim yalnız videonun izin verdiği noktalardan başlar; bu yüzden birkaç saniye önceden başlayabilir. Program bunu yazar. Tam yerinden kesmek için Kesim: Tam yerinden seçilir, o zaman video yeniden işlenir.
- Kayıpsız kesim MP4, MOV ve M4V içindir. MKV gibi türler ve birbirinden farklı videolar yeniden işlenir.
- Windows'un açamadığı görüntü türlerinde önizleme çıkmaz.
- Yeniden işlemede HDR renkler normale döner.
- Program imzalı değildir. Windows ilk açılışta "bilinmeyen yayıncı" uyarısı gösterebilir.

## Derleme

1. [Rust](https://rustup.rs) kur, `x86_64-pc-windows-gnu` araç takımını seç.
2. mingw-w64 kur ve `bin` klasörünü PATH'e ekle (`gcc` ve `windres` gerekir).
3. Bu klasörde `cargo build --release` çalıştır. Program `target\release\VideoMakasi.exe` olarak çıkar.

Klasör yolunda Türkçe harf varsa derlemeden önce `CARGO_TARGET_DIR` ile sade bir yol ver, örneğin `C:\derleme`.

---

<a id="english"></a>

# Video Cutter

Open a video, move the line, split it and remove the piece you don't want. A lossless cut copies the picture instead of re-encoding it, so it is fast and the quality stays the same. Free and open source, written in Rust, MIT licensed. Works in English and Turkish.

Made by Claude Opus 5.6 (designed, wrote and tested it on a real screen).

- Cut the start, the end or the middle
- Removed pieces stay faded on the strip, so you can bring them back
- Joins several videos into one
- Drag pieces to change their order
- Saves each piece as its own file
- Saves only the sound as a separate file
- Turns sideways videos and mutes the sound
- Never touches your original, the result is a new file
- Pick your own colors: ready palettes, or any main and background color

| Rotating the video, in Turkish | The middle piece is cut out |
|---|---|
| ![Rotating the video, in Turkish](resimler/don-tr.png) | ![The middle piece is cut out](resimler/ana-en.png) |

## Good to know

- A lossless cut can only start where the video allows it, so it may start a few seconds early. The program tells you. For an exact start choose Cut: Exact, which re-encodes the video.
- Lossless cutting works with MP4, MOV and M4V. Types like MKV and videos that differ from each other are re-encoded.
- There is no preview for video types that Windows itself can't show.
- Re-encoding turns HDR colours into normal ones.
- The program is not signed. Windows may show an "unknown publisher" warning on first run.

## Build

1. Install [Rust](https://rustup.rs) with the `x86_64-pc-windows-gnu` toolchain.
2. Install mingw-w64 and add its `bin` folder to PATH (`gcc` and `windres` are needed).
3. Run `cargo build --release` here. The program appears at `target\release\VideoMakasi.exe`.

## Kullanılan parçalar / Built with

- [egui / eframe](https://github.com/emilk/egui) (MIT / Apache-2.0)

