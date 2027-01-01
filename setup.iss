; The setup program of LCRacing LMU Result Tracker (Inno Setup). Made by build_setup.bat.
; For this Windows user only, so no administrator question. Settings live in AppData and are never touched.
#define App "LCRacing LMU Result Tracker"
#define Version "5.0.1"

[Setup]
AppId=LCRacing LMU Result Tracker
AppName={#App}
AppVersion={#Version}
AppPublisher=LC-Racing
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\{#App}
DisableProgramGroupPage=yes
OutputDir=dist
OutputBaseFilename=LCRacing-LMU-Result-Tracker-Setup-v{#Version}
SetupIconFile=assets\app.ico
UninstallDisplayIcon={app}\{#App}.exe
UninstallDisplayName={#App}
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern dark

[Tasks]
Name: "desktopicon"; Description: "Add a shortcut to the desktop"; GroupDescription: "Shortcuts:"

[Files]
Source: "target\release\lmu-pb.exe"; DestDir: "{app}"; DestName: "{#App}.exe"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#App}"; Filename: "{app}\{#App}.exe"
Name: "{autodesktop}\{#App}"; Filename: "{app}\{#App}.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\{#App}.exe"; Description: "Start {#App}"; Flags: nowait postinstall skipifsilent
