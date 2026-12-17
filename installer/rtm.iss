; RTM — Rust Traffic Monitor installer
; Build with: iscc installer\rtm.iss
; Output:    installer\dist\RTM-Setup.exe

#define AppName "RTM"
#define AppFullName "RTM — Rust Traffic Monitor"
#define AppVersion "0.1.3"
#define AppPublisher "parroto"
#define AppExe "rtm.exe"

[Setup]
AppId={{B7A1E2C4-3F6D-4B9A-8E1F-7A2D1C0E9F42}}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppFullName} {#AppVersion}
AppPublisher={#AppPublisher}
DefaultDirName={autopf}\RTM
DefaultGroupName={#AppName}
UninstallDisplayName={#AppFullName}
UninstallDisplayIcon={app}\{#AppExe}
OutputDir=dist
OutputBaseFilename=RTM-Setup
Compression=lzma2/ultra
SolidCompression=yes
WizardStyle=modern
PrivilegesRequired=admin
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesInstallIn64BitMode=x64compatible
ArchitecturesAllowed=x64compatible
SetupIconFile=..\assets\rtm-icon.ico
; Close a running RTM before installing/upgrading so the executable lock is
; released and setup can replace rtm.exe properly.
CloseApplications=yes
CloseApplicationsFilter=rtm.exe
DisableProgramGroupPage=yes
AppContact=parroto
VersionInfoDescription={#AppFullName}
VersionInfoCompany={#AppPublisher}
VersionInfoProductName={#AppFullName}
VersionInfoVersion={#AppVersion}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "Create a &desktop shortcut"; GroupDescription: "Additional shortcuts:"
Name: "autostart"; Description: "Start RTM automatically with Windows"; GroupDescription: "Startup:"

[Files]
Source: "..\target\release\{#AppExe}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\assets\rtm-icon.png"; DestDir: "{app}\assets"; Flags: ignoreversion

[Icons]
Name: "{group}\{#AppName}"; Filename: "{app}\{#AppExe}"
Name: "{group}\Uninstall {#AppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExe}"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; \
    ValueType: string; ValueName: "RTM"; ValueData: """{app}\{#AppExe}"""; \
    Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\{#AppExe}"; Description: "Launch {#AppName} now"; \
    Flags: nowait postinstall skipifsilent

[UninstallRun]
; Best-effort shutdown so files aren't locked during uninstall.
Filename: "{sys}\taskkill.exe"; Parameters: "/F /IM {#AppExe}"; \
    Flags: runhidden; RunOnceId: "KillRTM"

[Code]
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then begin
    if MsgBox('Keep RTM''s usage history and settings?' #13#10 #13#10
            + 'Click No to also delete the data folder under' #13#10
            + '%LOCALAPPDATA%\parroto\RTM.', mbConfirmation, MB_YESNO) = IDNO then
      DelTree(ExpandConstant('{localappdata}\parroto\RTM'), True, True, True);
  end;
end;
