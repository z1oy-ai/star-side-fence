; Установщик Star Side Fence (Inno Setup 6). Собирается в GitHub Actions.
[Setup]
AppId={{8E1C5B7A-4F2D-4C63-9A0E-5D7B2F9C1A34}
AppName=Star Side Fence
AppVersion={#Version}
AppPublisher=z1oy-ai
AppPublisherURL=https://github.com/z1oy-ai/star-side-fence
DefaultDirName={autopf}\Star Side Fence
DisableProgramGroupPage=yes
PrivilegesRequired=admin
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=StarSideFence-Setup
SetupIconFile=..\assets\app.ico
UninstallDisplayIcon={app}\StarSideFence.exe
WizardStyle=modern
Compression=lzma2
SolidCompression=yes
CloseApplications=no

[Languages]
Name: "ru"; MessagesFile: "compiler:Languages\Russian.isl"

[Tasks]
Name: "autostart"; Description: "Запускать вместе с Windows"
Name: "desktopicon"; Description: "Значок на рабочем столе"; Flags: unchecked

[Files]
Source: "..\target\release\star-side-fence.exe"; DestDir: "{app}"; DestName: "StarSideFence.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Star Side Fence"; Filename: "{app}\StarSideFence.exe"
Name: "{autodesktop}\Star Side Fence"; Filename: "{app}\StarSideFence.exe"; Tasks: desktopicon

[Registry]
Root: HKLM; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "StarSideFence"; ValueData: """{app}\StarSideFence.exe"""; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\StarSideFence.exe"; Description: "Запустить Star Side Fence"; Flags: nowait postinstall skipifsilent runasoriginaluser
; тихое обновление: запускаем снова без прав администратора
Filename: "{app}\StarSideFence.exe"; Flags: nowait runasoriginaluser; Check: WizardSilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM StarSideFence.exe"; Flags: runhidden; RunOnceId: "stop"

[Code]
// перед копированием закрываем запущенную программу
function PrepareToInstall(var NeedsRestart: Boolean): String;
var
  Code: Integer;
begin
  Exec(ExpandConstant('{sys}\taskkill.exe'), '/F /IM StarSideFence.exe', '', SW_HIDE, ewWaitUntilTerminated, Code);
  Sleep(500);
  Result := '';
end;
