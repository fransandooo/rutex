; dist\rutex-windows-setup.exe: next to no questions, no administrator. rutex itself
; gets LaTeX the first time it opens. Needs dist\rutex (see bundle.sh):
;   iscc /DVersion=0.3.0 packaging\windows\rutex.iss
[Setup]
AppId=dev.fran.Rutex
AppName=rutex
AppVersion={#Version}
AppVerName=rutex {#Version}
AppPublisher=Francisco Sandoval
AppPublisherURL=https://github.com/fransandooo/rutex
VersionInfoVersion={#Version}
DefaultDirName={autopf}\rutex
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
SourceDir=..\..
OutputDir=dist
OutputBaseFilename=rutex-windows-setup
SetupIconFile=data\rutex.ico
UninstallDisplayIcon={app}\bin\rutex.exe
UninstallDisplayName=rutex
WizardStyle=modern
DisableWelcomePage=yes
DisableDirPage=yes
DisableProgramGroupPage=yes
DisableReadyPage=yes
CloseApplications=yes
ChangesAssociations=yes
Compression=lzma2/max
SolidCompression=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: desktop; Description: "{cm:CreateDesktopIcon}"

; What a version leaves out must not stay from the one before.
[InstallDelete]
Type: filesandordirs; Name: "{app}\bin"
Type: filesandordirs; Name: "{app}\lib"
Type: filesandordirs; Name: "{app}\share"

[Files]
Source: "dist\rutex\*"; DestDir: "{app}"; Flags: recursesubdirs ignoreversion

[Icons]
Name: "{autoprograms}\rutex"; Filename: "{app}\bin\rutex.exe"; AppUserModelID: "dev.fran.Rutex"
Name: "{autodesktop}\rutex"; Filename: "{app}\bin\rutex.exe"; AppUserModelID: "dev.fran.Rutex"; Tasks: desktop

; In "Open with" for .tex and .bib, without taking them from another program.
[Registry]
Root: HKCU; Subkey: "Software\Classes\rutex.document"; ValueType: string; ValueData: "LaTeX"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\rutex.document\DefaultIcon"; ValueType: string; ValueData: "{app}\bin\rutex.exe,0"
Root: HKCU; Subkey: "Software\Classes\rutex.document\shell\open\command"; ValueType: string; ValueData: """{app}\bin\rutex.exe"" ""%1"""
Root: HKCU; Subkey: "Software\Classes\.tex\OpenWithProgids"; ValueType: string; ValueName: "rutex.document"; ValueData: ""; Flags: uninsdeletevalue
Root: HKCU; Subkey: "Software\Classes\.bib\OpenWithProgids"; ValueType: string; ValueName: "rutex.document"; ValueData: ""; Flags: uninsdeletevalue

[Run]
Filename: "{app}\bin\rutex.exe"; Description: "{cm:LaunchProgram,rutex}"; Flags: nowait postinstall skipifsilent

; The LaTeX that rutex installed and what can be made again. Never the version
; history, which is the user's work.
[UninstallDelete]
Type: filesandordirs; Name: "{localappdata}\rutex\tex"
Type: filesandordirs; Name: "{localappdata}\rutex\cache"
Type: files; Name: "{localappdata}\rutex\TinyTeX-*"
Type: filesandordirs; Name: "{commonappdata}\rutex\tex"
