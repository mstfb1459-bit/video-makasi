; Corseus ortak kurulum şablonu (Inno Setup 7). Projeye özel bilgiler kurulum.iss içinde tanımlanır:
;   Ad, Kimlik (GUID), Exe, Surum, Kaynak (derlenen dosyaların klasörü), Cikti, Kilit (açık programın mutex adı), Veri (ayar klasörü)
;   Kabuk tanımlıysa kurulumda "exe --kur", kaldırmada "exe --kaldir" çalışır.
; Yönetici izni istemez; yalnız kuran kullanıcıya kurar.

[Setup]
AppId={{{#Kimlik}}
AppName={#Ad}
AppVersion={#Surum}
AppVerName={#Ad} {#Surum}
AppPublisher=Corseus
AppPublisherURL={#Site}
AppSupportURL={#Site}
VersionInfoVersion={#Surum}
VersionInfoDescription={#Ad}
DefaultDirName={autopf}\{#Ad}
DisableProgramGroupPage=yes
DisableDirPage=auto
DisableWelcomePage=no
PrivilegesRequired=lowest
SetupArchitecture=x64
MinVersion=10.0
Compression=lzma2/max
SolidCompression=yes
CloseApplications=yes
RestartApplications=no
UninstallDisplayName={#Ad}
UninstallDisplayIcon={app}\{#Exe}
OutputDir={#Cikti}
OutputBaseFilename={#CiktiAdi}
SetupIconFile={#Simge}
; Windows Türkçeyse Türkçe, değilse İngilizce; programın kendisi de aynı kuralı izler.
ShowLanguageDialog=auto
WizardStyle=modern dynamic
WizardImageFile={#YanResim}
WizardSmallImageFile={#Resim}
#ifdef Lisans
LicenseFile={#Lisans}
#endif

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "tr"; MessagesFile: "compiler:Languages\Turkish.isl"

[CustomMessages]
en.AcikKaldir=%1 is open. Close it first, then press Retry.
tr.AcikKaldir=%1 açık. Önce onu kapat, sonra Yeniden Dene'ye bas.
en.VeriSil=Also delete your settings and history? Your own files are not touched.
tr.VeriSil=Ayarların ve geçmişin de silinsin mi? Kendi dosyalarına dokunulmaz.

[Tasks]
Name: "masaustu"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"

[Icons]
Name: "{autoprograms}\{#Ad}"; Filename: "{app}\{#Exe}"
Name: "{autodesktop}\{#Ad}"; Filename: "{app}\{#Exe}"; Tasks: masaustu

[Run]
#ifdef Kabuk
Filename: "{app}\{#Exe}"; Parameters: "--kur"; Flags: runhidden
#endif
Filename: "{app}\{#Exe}"; Description: "{cm:LaunchProgram,{#Ad}}"; Flags: nowait postinstall skipifsilent

#ifdef Kabuk
[UninstallRun]
Filename: "{app}\{#Exe}"; Parameters: "--kaldir"; Flags: runhidden; RunOnceId: "kabuk"
#endif

[Code]
function InitializeUninstall(): Boolean;
begin
  Result := True;
  while Result and CheckForMutexes('{#Kilit}') do
    Result := SuppressibleMsgBox(FmtMessage(CustomMessage('AcikKaldir'), ['{#Ad}']), mbInformation, MB_RETRYCANCEL, IDCANCEL) = IDRETRY;
end;

procedure CurUninstallStepChanged(Adim: TUninstallStep);
var
  Veri: String;
begin
  Veri := ExpandConstant('{#Veri}');
  if (Adim = usPostUninstall) and DirExists(Veri) then
    if SuppressibleMsgBox(CustomMessage('VeriSil'), mbConfirmation, MB_YESNO or MB_DEFBUTTON2, IDNO) = IDYES then
      DelTree(Veri, True, True, True);
end;