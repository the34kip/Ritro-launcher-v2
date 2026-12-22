; Inno Setup 6 script for Ritro Launcher
; Build (after cargo build --release):
;   ISCC /DMyAppVersion=1.0.0 /DMyAppSizeBytes=8000000 installer\installer.iss
; Output: dist\RitroLauncher-Setup.exe
;
; Silent install (Inno native switches):
;   RitroLauncher-Setup.exe /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
;   Optional: /ALLUSERS or /CURRENTUSER, /DIR="C:\Path", /TASKS="desktopicon",
;             /LAUNCH=1 (start the launcher after a silent install)
;
; Auto-update hook (read by the app / a future updater):
;   - Uninstall metadata: DisplayName, DisplayVersion, Publisher, URLUpdateInfo
;   - {app}\update.json and HKA\Software\RitroHub\Ritro Launcher (Version, UpdateUrl)
;   - Update check: lists https://api.github.com/repos/the34kip/Ritro-launcher-v2/releases and picks the newest launcher-v* tag
;     (human page: https://github.com/the34kip/Ritro-launcher-v2/releases/latest)
;   - Registry uses HKA (HKLM in all-users mode, HKCU in per-user mode) only, never HKCR,
;     so a per-user install (PrivilegesRequired=lowest) needs no administrator rights.

#ifndef MyAppVersion
  #define MyAppVersion "1.0.0"
#endif
#ifndef MyAppSizeBytes
  #define MyAppSizeBytes 8000000
#endif

#define MyAppName "Ritro Launcher"
#define MyAppPublisher "RitroHub"
#define MyAppURL "https://ritrohub.ir"
#define MyAppSupportURL "https://ritrohub.ir"
#define MyAppUpdatesPage "https://github.com/the34kip/Ritro-launcher-v2/releases/latest"
#define MyAppUpdatesAPI "https://api.github.com/repos/the34kip/Ritro-launcher-v2/releases?per_page=100"
#define MyAppExeName "ritro-launcher.exe"
#define MyAppIcon "..\assets\icon.ico"

[Setup]
AppId={{8B6D3B34-5D2F-4E9A-9C1A-7F0E2A8C4B11}
AppName={#MyAppName}
AppVersion={#MyAppVersion}
AppVerName={#MyAppName} {#MyAppVersion}
AppPublisher={#MyAppPublisher}
AppPublisherURL={#MyAppURL}
AppSupportURL={#MyAppSupportURL}
AppUpdatesURL={#MyAppUpdatesPage}
AppCopyright=Copyright (c) 2026 {#MyAppPublisher}
VersionInfoVersion={#MyAppVersion}.0
VersionInfoProductVersion={#MyAppVersion}
VersionInfoProductName={#MyAppName}
VersionInfoCompany={#MyAppPublisher}
VersionInfoDescription={#MyAppName} Setup
VersionInfoCopyright=Copyright (c) 2026 {#MyAppPublisher}
DefaultDirName={autopf}\Ritro Launcher
DefaultGroupName={#MyAppName}
DisableProgramGroupPage=yes
DisableDirPage=no
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog commandline
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0
OutputDir=..\dist
OutputBaseFilename=RitroLauncher-Setup
SetupIconFile={#MyAppIcon}
UninstallDisplayIcon={app}\{#MyAppExeName}
UninstallDisplayName={#MyAppName}
UninstallDisplaySize={#MyAppSizeBytes}
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
SetupLogging=yes
UsePreviousAppDir=yes
UsePreviousTasks=yes

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: checkedonce

[Files]
Source: "..\target\release\{#MyAppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README-RS-FA.md"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{group}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"
Name: "{group}\Uninstall {#MyAppName}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#MyAppName}"; Filename: "{app}\{#MyAppExeName}"; IconFilename: "{app}\{#MyAppExeName}"; Tasks: desktopicon

[Registry]
Root: HKA; Subkey: "Software\RitroHub\Ritro Launcher"; ValueType: string; ValueName: "InstallDir"; ValueData: "{app}"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\RitroHub\Ritro Launcher"; ValueType: string; ValueName: "Version"; ValueData: "{#MyAppVersion}"
Root: HKA; Subkey: "Software\RitroHub\Ritro Launcher"; ValueType: string; ValueName: "UpdateUrl"; ValueData: "{#MyAppUpdatesPage}"
Root: HKA; Subkey: "Software\RitroHub\Ritro Launcher"; ValueType: string; ValueName: "UpdateApiUrl"; ValueData: "{#MyAppUpdatesAPI}"
Root: HKA; Subkey: "Software\RitroHub\Ritro Launcher"; ValueType: string; ValueName: "ExeName"; ValueData: "{#MyAppExeName}"
Root: HKA; Subkey: "Software\Classes\ritro"; ValueType: string; ValueName: ""; ValueData: "URL:Ritro Protocol"; Flags: uninsdeletekey
Root: HKA; Subkey: "Software\Classes\ritro"; ValueType: string; ValueName: "URL Protocol"; ValueData: ""
Root: HKA; Subkey: "Software\Classes\ritro\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#MyAppExeName},0"
Root: HKA; Subkey: "Software\Classes\ritro\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#MyAppExeName}"" ""%1"""

[Run]
Filename: "{app}\{#MyAppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(MyAppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent

[UninstallDelete]
Type: files; Name: "{app}\update.json"

[Code]
procedure CurStepChanged(CurStep: TSetupStep);
var
  AppDir: String;
  JsonDir: String;
  UpdateJson: String;
  ResultCode: Integer;
begin
  if CurStep = ssPostInstall then
  begin
    AppDir := ExpandConstant('{app}');
    JsonDir := AppDir;
    StringChangeEx(JsonDir, '\', '\\', True);
    UpdateJson :=
      '{' + #13#10 +
      '  "app": "{#MyAppName}",' + #13#10 +
      '  "version": "{#MyAppVersion}",' + #13#10 +
      '  "install_dir": "' + JsonDir + '",' + #13#10 +
      '  "update_url": "{#MyAppUpdatesPage}",' + #13#10 +
      '  "api_url": "{#MyAppUpdatesAPI}",' + #13#10 +
      '  "release_tag_prefix": "launcher-v",' + #13#10 +
      '  "assets": { "app": "{#MyAppExeName}", "installer": "RitroLauncher-Setup.exe" }' + #13#10 +
      '}';
    SaveStringToFile(ExpandConstant('{app}\update.json'), UpdateJson, False);

    if WizardSilent and (CompareText(ExpandConstant('{param:LAUNCH|0}'), '1') = 0) then
      Exec(ExpandConstant('{app}\{#MyAppExeName}'), '', AppDir, SW_SHOWNORMAL, ewNoWait, ResultCode);
  end;
end;
