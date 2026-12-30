; Video Makası kurulum programı: ISCC /DKaynak=<release klasörü> kurulum.iss
#define Ad "Video Makası"
#define Kimlik "609B934B-0AAD-5D75-8715-F0E0758735A7"
#define Exe "VideoMakasi.exe"
#ifndef Kaynak
  #define Kaynak SourcePath + "..\target\release"
#endif
#define Surum GetStringFileInfo(Kaynak + "\" + Exe, "ProductVersion")
#define Site "https://github.com/mstfb1459-bit/video-makasi"
#ifndef Cikti
  #define Cikti SourcePath + "..\indir"
#endif
#define CiktiAdi "VideoMakasi-Setup"
#define Simge SourcePath + "logo.ico"
#define Resim SourcePath + "logo.png"
#define YanResim SourcePath + "yan.png"
#define Kilit "Local\Corseus.VideoMakasi"
#define Veri "{localappdata}\Corseus\VideoMakasi"

#include "sablon.iss"

[Files]
Source: "{#Kaynak}\{#Exe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
