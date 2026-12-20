; RTM — Rust Traffic Monitor installer
; Build with: iscc installer\rtm.iss
; Output:    installer\dist\RTM-Setup.exe

#define AppName "RTM"
#define AppFullName "RTM — Rust Traffic Monitor"
#define AppVersion "0.1.5"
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
; Updates/repairs reuse the existing folder — don't ask for it again.
DisableDirPage=auto
LicenseFile=EULA.txt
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
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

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
const
  UninstKey = 'Software\Microsoft\Windows\CurrentVersion\Uninstall\{B7A1E2C4-3F6D-4B9A-8E1F-7A2D1C0E9F42}_is1';

var
  MaintPage: TInputOptionWizardPage;
  PrevVersion, PrevUninstaller: String;
  CancelSilently: Boolean;

// Previous install can be per-machine (64/32-bit view) or per-user.
function FindPreviousInstall(): Boolean;
var
  Roots: array[0..2] of Integer;
  I: Integer;
begin
  Roots[0] := HKLM64; Roots[1] := HKLM32; Roots[2] := HKCU;
  for I := 0 to 2 do
    if RegQueryStringValue(Roots[I], UninstKey, 'DisplayVersion', PrevVersion) then begin
      RegQueryStringValue(Roots[I], UninstKey, 'UninstallString', PrevUninstaller);
      Result := True;
      Exit;
    end;
  Result := False;
end;

// <0: installed is older, 0: same, >0: installed is newer.
function CompareWithInstalled(): Integer;
var
  Old, New: Int64;
begin
  if StrToVersion(PrevVersion, Old) and StrToVersion('{#AppVersion}', New) then
    Result := ComparePackedVersion(Old, New)
  else
    Result := -1; // unreadable version: treat as an update
end;

procedure InitializeWizard();
var
  Cmp: Integer;
  Action: String;
begin
  if not FindPreviousInstall() then Exit;

  Cmp := CompareWithInstalled();
  if Cmp < 0 then
    Action := 'Update RTM ' + PrevVersion + ' to {#AppVersion}'
  else if Cmp = 0 then
    Action := 'Repair RTM {#AppVersion} (reinstall the program files)'
  else
    Action := 'Downgrade RTM ' + PrevVersion + ' to the older {#AppVersion}';

  MaintPage := CreateInputOptionPage(wpWelcome,
    'RTM is already installed',
    'Version ' + PrevVersion + ' was found on this PC.',
    'Choose what Setup should do, then click Next. Your settings and usage history are kept either way.',
    True, False);
  MaintPage.Add(Action);
  MaintPage.Add('Remove RTM ' + PrevVersion + ' from this PC');
  MaintPage.SelectedValueIndex := 0;
end;

function NextButtonClick(CurPageID: Integer): Boolean;
var
  Code: Integer;
begin
  Result := True;
  if (MaintPage <> nil) and (CurPageID = MaintPage.ID) and (MaintPage.SelectedValueIndex = 1) then begin
    // Hand over to the existing uninstaller (it asks about keeping data),
    // then leave Setup without installing anything.
    if not Exec(RemoveQuotes(PrevUninstaller), '', '', SW_SHOW, ewWaitUntilTerminated, Code) then
      MsgBox('Could not start the RTM uninstaller.', mbError, MB_OK);
    CancelSilently := True;
    WizardForm.Close;
    Result := False;
  end;
end;

procedure CancelButtonClick(CurPageID: Integer; var Cancel, Confirm: Boolean);
begin
  if CancelSilently then Confirm := False;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usPostUninstall then begin
    if MsgBox('Keep RTM''s usage history and settings?' #13#10 #13#10
            + 'Click No to also delete the data folder under' #13#10
            + '%LOCALAPPDATA%\parroto\RTM.', mbConfirmation, MB_YESNO) = IDNO then
      DelTree(ExpandConstant('{localappdata}\parroto\RTM'), True, True, True);
  end;
end;
