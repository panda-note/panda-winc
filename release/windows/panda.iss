#ifndef ReleaseVersion
  #error Define ReleaseVersion from VERSION
#endif

[Setup]
AppId=org.panda-note.desktop-next
AppName=Panda Note
AppVersion={#ReleaseVersion}
VersionInfoVersion={#ReleaseVersion}.0
AppPublisher=Panda Note
DefaultDirName={localappdata}\Programs\Panda Desktop Next
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
DisableProgramGroupPage=yes
UninstallDisplayIcon={app}\panda.exe
SetupIconFile=..\..\crates\winc-app\assets\panda.ico
OutputDir=..\out
OutputBaseFilename=PandaDesktopNext-{#ReleaseVersion}-windows-x86_64-setup
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
CloseApplications=yes
RestartApplications=no

[Files]
Source: "panda-readme.md"; DestDir: "{app}"; DestName: "README.md"; Flags: ignoreversion
Source: "..\..\target\release\panda.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\NOTICE"; DestDir: "{app}"; Flags: ignoreversion

[InstallDelete]
; Only the obsolete packaged NSH runtime. Never recurse into the user data folder.
Type: files; Name: "{app}\nsh\assets\nsh-updater.json"
Type: files; Name: "{app}\nsh\app.json"
Type: files; Name: "{app}\nsh\bundle.js"
Type: files; Name: "{app}\nsh\bundle.nshc"
Type: files; Name: "{app}\nsh\icon.ico"
Type: dirifempty; Name: "{app}\nsh\assets"
Type: dirifempty; Name: "{app}\nsh"
Type: files; Name: "{app}\LICENSES\IBM-Plex-Sans.txt"
Type: dirifempty; Name: "{app}\LICENSES"
Type: files; Name: "{app}\panda-tui.exe"
Type: files; Name: "{app}\nsvim.exe"
Type: files; Name: "{app}\nsvim-tui.exe"

[Icons]
Name: "{userprograms}\Panda Note"; Filename: "{app}\panda.exe"; WorkingDir: "{app}"
Name: "{userprograms}\Panda Note Quick Capture"; Filename: "{app}\panda.exe"; Parameters: """panda-note://capture"""; WorkingDir: "{app}"

[Registry]
Root: HKCU; Subkey: "Software\Classes\panda-note"; ValueType: string; ValueName: ""; ValueData: "URL:Panda Note"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\panda-note"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKCU; Subkey: "Software\Classes\panda-note\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: """{app}\panda.exe"",0"
Root: HKCU; Subkey: "Software\Classes\panda-note\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\panda.exe"" ""%1"""

[Run]
Filename: "{app}\panda.exe"; Description: "Open Panda Note"; Flags: nowait postinstall skipifsilent
