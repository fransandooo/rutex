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
; Two at once would step on each other.
SetupMutex=dev.fran.Rutex.Setup
ChangesAssociations=yes
Compression=lzma2/max
SolidCompression=yes

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
Name: "es"; MessagesFile: "compiler:Languages\Spanish.isl"

[Tasks]
Name: desktop; Description: "{cm:CreateDesktopIcon}"

; rutex runs this by itself when it closes, maybe with the computer about to be
; turned off. So everything is copied to a folder apart, and only when it is
; whole the folders change places (see [Code]): there is always a rutex that works.
[InstallDelete]
Type: filesandordirs; Name: "{app}\new"

[Files]
Source: "dist\rutex\*"; DestDir: "{app}\new"; Flags: recursesubdirs ignoreversion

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
Type: filesandordirs; Name: "{app}\bin"
Type: filesandordirs; Name: "{app}\lib"
Type: filesandordirs; Name: "{app}\share"
Type: filesandordirs; Name: "{app}\new"
Type: filesandordirs; Name: "{app}\old"
Type: filesandordirs; Name: "{localappdata}\rutex\tex"
Type: filesandordirs; Name: "{localappdata}\rutex\cache"
Type: files; Name: "{localappdata}\rutex\TinyTeX-*"
Type: filesandordirs; Name: "{commonappdata}\rutex\tex"

[Code]
{ When it is not silent, it offers to close the rutex that is open. }
procedure RegisterExtraCloseApplicationsResources;
var
  Exe: String;
begin
  Exe := ExpandConstant('{app}\bin\rutex.exe');
  if FileExists(Exe) then
    RegisterExtraCloseApplicationsResource(False, Exe);
end;

{ A folder can't be moved while something in it is in use: rutex that has not
  finished closing, or the antivirus having a look at what is new. }
function Move(Source, Dest: String): Boolean;
var
  N: Integer;
begin
  Result := not DirExists(Source);
  N := 0;
  while not Result and (N < 60) do begin
    Result := RenameFile(Source, Dest);
    if not Result then
      Sleep(500);
    N := N + 1;
  end;
end;

procedure PutBack(App, Name: String);
begin
  if DirExists(App + '\old\' + Name) then begin
    DelTree(App + '\' + Name, True, True, True);
    RenameFile(App + '\old\' + Name, App + '\' + Name);
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  App: String;
  Done: Boolean;
begin
  if CurStep <> ssPostInstall then
    exit;
  App := ExpandConstant('{app}');
  DelTree(App + '\old', True, True, True);
  ForceDirectories(App + '\old');
  { One after another: the first that fails is the last. }
  Done := Move(App + '\bin', App + '\old\bin');
  if Done then Done := Move(App + '\lib', App + '\old\lib');
  if Done then Done := Move(App + '\share', App + '\old\share');
  if Done then Done := Move(App + '\new\lib', App + '\lib');
  if Done then Done := Move(App + '\new\share', App + '\share');
  if Done then Done := Move(App + '\new\bin', App + '\bin');
  if not Done then begin
    PutBack(App, 'bin');
    PutBack(App, 'lib');
    PutBack(App, 'share');
    SuppressibleMsgBox('rutex is open: close it and run this again.' + #13#10 + 'rutex está abierto: ciérralo y vuelve a ejecutar esto.', mbError, MB_OK, IDOK);
  end;
  DelTree(App + '\old', True, True, True);
  DelTree(App + '\new', True, True, True);
end;
