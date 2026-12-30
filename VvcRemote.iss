; Inno Setup Script for Vvc Remote (Rust v2.1)
; Builds a lightweight, silent-autostart Windows installer with custom logo icon.

#define MyAppName "Vvc Remote"
#define MyAppVersion "2.7.0"
#define MyAppPublisher "IT VVC"
#define MyAppURL "https://github.com/itbtdeveloper123-png/Vvc-Remote-Desktop"
#define MyAppExeName "VvcRemote_Rust.exe"

[Setup]
AppId={{8F3A2B1C-4D5E-4F6A-9B8C-7D6E5F4A3B2C}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} v{#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppURL}
AppUpdatesURL={#MyAppURL}/releases
; Install per-user so GitHub in-app auto-update can replace the exe without UAC prompt.
PrivilegesRequired=lowest
DefaultDirName={localappdata}\Programs\VvcRemote
DefaultGroupName={#MyAppName}
AllowNoIcons=yes
OutputDir=dist
OutputBaseFilename=VvcRemote_Setup_Rust
SetupIconFile=assets\icon.ico
UninstallDisplayIcon={app}\{#MyAppExeName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
ArchitecturesInstallIn64BitMode=x64compatible

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "autostart"; Description: "Start Vvc Remote silently in System Tray on Windows boot (Recommended)"; GroupDescription: "Startup:"

[Files]
Source: "dist\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "assets\icon.ico"; DestDir: "{app}"; Flags: ignoreversion
Source: "github_release\IT_VVC_Trust.cer"; DestDir: "{app}"; Flags: ignoreversion skipifsourcedoesntexist

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\icon.ico"
Name: "{group}\Uninstall {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\icon.ico"; Tasks: desktopicon

[Registry]
; Silent auto-start in System Tray (--background) so no popup interrupts boot
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "VvcRemoteRust"; ValueData: """{app}\{#MyAppExeName}"" --background"; Flags: uninsdeletevalue; Tasks: autostart

[Run]
; Trust IT VVC certificate automatically so future checks show Publisher: IT VVC (no PowerShell needed)
Filename: "certutil.exe"; Parameters: "-user -addstore -f Root ""{app}\IT_VVC_Trust.cer"""; Flags: runhidden waituntilterminated skipifdoesntexist
; Best-effort firewall rule for Direct P2P (1-Hop) port 8810 (succeeds when elevated; app falls back to Relay otherwise)
Filename: "netsh.exe"; Parameters: "advfirewall firewall add rule name=""VvcRemote-DirectP2P-8810"" dir=in action=allow protocol=TCP localport=8810"; Flags: runhidden waituntilterminated
Filename: "{app}\{#MyAppExeName}"; Description: "Launch {#MyAppName} now"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#MyAppExeName}"; Parameters: "--background"; Flags: nowait skipifnotsilent

[UninstallRun]
Filename: "netsh.exe"; Parameters: "advfirewall firewall delete rule name=""VvcRemote-DirectP2P-8810"""; Flags: runhidden waituntilterminated; RunOnceId: "RemoveVvcFirewall8810"

[Code]
function InitializeSetup(): Boolean;
var
  ResultCode: Integer;
begin
  // Gracefully stop running instances before overwriting exe
  Exec('taskkill.exe', '/F /IM {#MyAppExeName}', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Result := True;
end;

function InitializeUninstall(): Boolean;
var
  ResultCode: Integer;
begin
  Exec('taskkill.exe', '/F /IM {#MyAppExeName}', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
  Result := True;
end;
