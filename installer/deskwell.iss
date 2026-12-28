; Inno Setup script for the DeskWell installer.
; Build it after "cargo build --release" with:
;   iscc /DVersion=0.1.0 installer\deskwell.iss

#ifndef Version
  #error Pass the version, for example /DVersion=0.1.0
#endif

[Setup]
; Windows uses this ID to find an older version. Never change it.
AppId={{7A639020-8289-4ADA-9F7D-D27AC05864B0}
AppName=DeskWell
AppVersion={#Version}
AppVerName=DeskWell {#Version}
AppPublisher=khorshedsadhin
AppPublisherURL=https://github.com/khorshedsadhin/deskwell
VersionInfoVersion={#Version}
; Installs for the current user only, so no admin rights are needed.
PrivilegesRequired=lowest
DefaultDirName={autopf}\DeskWell
DisableDirPage=yes
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
; An update has to replace the running app.
CloseApplications=force
RestartApplications=no
SetupIconFile=..\assets\deskwell.ico
UninstallDisplayIcon={app}\deskwell.exe
WizardStyle=modern
SolidCompression=yes
OutputDir=..\target\installer
OutputBaseFilename=DeskWell-Setup-{#Version}

[Tasks]
; An update leaves the choice made in the tray menu alone.
Name: startup; Description: "Start DeskWell with Windows"; Flags: checkedonce

[Files]
Source: "..\target\release\deskwell.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\DeskWell"; Filename: "{app}\deskwell.exe"

[Registry]
; The same value that src/startup.rs writes.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "DeskWell"; ValueData: """{app}\deskwell.exe"""; Tasks: startup
; Uninstalling removes it, even if it was turned on in the tray menu.
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: none; ValueName: "DeskWell"; Flags: uninsdeletevalue

[Run]
Filename: "{app}\deskwell.exe"; Description: "Start DeskWell now"; Flags: nowait postinstall skipifsilent

[UninstallRun]
Filename: "{sys}\taskkill.exe"; Parameters: "/f /im deskwell.exe"; Flags: runhidden; RunOnceId: "StopDeskWell"
