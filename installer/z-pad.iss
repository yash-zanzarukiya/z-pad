; Z Pad Windows Installer (Inno Setup 6)
; Per-user install with zero UAC admin prompt, clean Default Apps / Open With
; registration, optional startup entry, and safe upgrade / uninstall behavior.

#ifndef AppVersion
  #define AppVersion "0.2.0"
#endif

#define AppName "Z Pad"
#define AppPublisher "Yash Zanzarukiya"
#define AppExeName "z-pad.exe"
#define CliExeName "zp.exe"
#define AppDescription "Fast native note taker and single-file editor"

[Setup]
AppId={{8F6A2E4C-7C41-4A1E-9E72-4B7E9D31A2C0}
AppName={#AppName}
AppVersion={#AppVersion}
AppVerName={#AppName} {#AppVersion}
AppPublisher={#AppPublisher}
DefaultDirName={localappdata}\Programs\Z Pad
DefaultGroupName={#AppName}
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\target\installer
OutputBaseFilename=ZPad-Setup-{#AppVersion}
SetupIconFile=..\assets\app-icon.ico
UninstallDisplayIcon={app}\{#AppExeName}
UninstallDisplayName={#AppName}
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
ChangesAssociations=yes
ChangesEnvironment=yes
AppMutex=Local\ZPadGPUI_SingleInstance_v2
CloseApplications=yes
CloseApplicationsFilter={#AppExeName}
RestartApplications=no
VersionInfoVersion={#AppVersion}.0
VersionInfoCompany={#AppPublisher}
VersionInfoDescription={#AppName} Installer
VersionInfoProductName={#AppName}
VersionInfoProductVersion={#AppVersion}
VersionInfoCopyright=Copyright (c) 2026 {#AppPublisher}

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "fileassoc"; Description: "Register {#AppName} for .md, .markdown, and .txt (Open with && Default apps)"; GroupDescription: "File integration:"
Name: "contextmenu"; Description: "Add ""Open with {#AppName}"" to Explorer right-click menu"; GroupDescription: "File integration:"
Name: "addtopath"; Description: "Add ""zp"" CLI command to user PATH"; GroupDescription: "File integration:"
Name: "autostart"; Description: "Launch {#AppName} when Windows starts"; GroupDescription: "Additional options:"; Flags: unchecked
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "Additional options:"; Flags: unchecked

[Files]
Source: "..\target\release\{#AppExeName}"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\target\release\{#CliExeName}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Comment: "{#AppDescription}"
Name: "{autodesktop}\{#AppName}"; Filename: "{app}\{#AppExeName}"; Comment: "{#AppDescription}"; Tasks: desktopicon

[Registry]
; App Paths & Applications registration (enables Win+R "zp" and Open With metadata)
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#CliExeName}"; ValueType: string; ValueName: ""; ValueData: "{app}\{#CliExeName}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#CliExeName}"; ValueType: string; ValueName: "Path"; ValueData: "{app}"
Root: HKCU; Subkey: "Software\Classes\Applications\{#AppExeName}"; ValueType: string; ValueName: "FriendlyAppName"; ValueData: "{#AppName}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Applications\{#AppExeName}\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"
Root: HKCU; Subkey: "Software\Classes\Applications\{#AppExeName}\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" ""%1"""

; Optional startup on Windows login (cleaned up on uninstall even if set earlier)
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "ZPad"; ValueData: """{app}\{#AppExeName}"""; Flags: uninsdeletevalue; Tasks: autostart

; File associations: ProgIDs + OpenWithProgids + Windows Default Apps Capabilities
; Never overwrites UserChoice or existing default file owners.
Root: HKCU; Subkey: "Software\Classes\ZPad.md"; ValueType: string; ValueName: ""; ValueData: "Markdown Document"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\ZPad.md\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\ZPad.md\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" ""%1"""; Tasks: fileassoc

Root: HKCU; Subkey: "Software\Classes\ZPad.markdown"; ValueType: string; ValueName: ""; ValueData: "Markdown Document"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\ZPad.markdown\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\ZPad.markdown\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" ""%1"""; Tasks: fileassoc

Root: HKCU; Subkey: "Software\Classes\ZPad.txt"; ValueType: string; ValueName: ""; ValueData: "Text Document"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\ZPad.txt\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\{#AppExeName},0"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\ZPad.txt\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" ""%1"""; Tasks: fileassoc

Root: HKCU; Subkey: "Software\Classes\.md\OpenWithProgids"; ValueType: string; ValueName: "ZPad.md"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.markdown\OpenWithProgids"; ValueType: string; ValueName: "ZPad.markdown"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc
Root: HKCU; Subkey: "Software\Classes\.txt\OpenWithProgids"; ValueType: string; ValueName: "ZPad.txt"; ValueData: ""; Flags: uninsdeletevalue; Tasks: fileassoc

Root: HKCU; Subkey: "Software\ZPad\Capabilities"; ValueType: string; ValueName: "ApplicationName"; ValueData: "{#AppName}"; Flags: uninsdeletekey; Tasks: fileassoc
Root: HKCU; Subkey: "Software\ZPad\Capabilities"; ValueType: string; ValueName: "ApplicationDescription"; ValueData: "{#AppDescription}"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\ZPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".md"; ValueData: "ZPad.md"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\ZPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".markdown"; ValueData: "ZPad.markdown"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\ZPad\Capabilities\FileAssociations"; ValueType: string; ValueName: ".txt"; ValueData: "ZPad.txt"; Tasks: fileassoc
Root: HKCU; Subkey: "Software\RegisteredApplications"; ValueType: string; ValueName: "{#AppName}"; ValueData: "Software\ZPad\Capabilities"; Flags: uninsdeletevalue; Tasks: fileassoc

; Optional Explorer right-click "Open with Z Pad" for any file
Root: HKCU; Subkey: "Software\Classes\*\shell\ZPadOpenWith"; ValueType: string; ValueName: ""; ValueData: "Open with {#AppName}"; Flags: uninsdeletekey; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\*\shell\ZPadOpenWith"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\{#AppExeName},0"; Tasks: contextmenu
Root: HKCU; Subkey: "Software\Classes\*\shell\ZPadOpenWith\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#AppExeName}"" ""%1"""; Tasks: contextmenu

[Run]
Filename: "{app}\{#AppExeName}"; Description: "{cm:LaunchProgram,{#StringChange(AppName, '&', '&&')}}"; Flags: nowait postinstall skipifsilent
Filename: "{app}\{#AppExeName}"; Flags: nowait postinstall; Check: IsSilentRelaunch

[Code]
// Relaunch only when invoked by Z Pad's own in-app updater (/RELAUNCH=1).
function IsSilentRelaunch: Boolean;
begin
  Result := ExpandConstant('{param:RELAUNCH|0}') = '1';
end;

// Always remove any legacy HKCU Run\ZPad startup entry on uninstall, even if
// the user upgraded from an older build that registered it outside Inno Setup.
function NeedsAddPath(Param: string): Boolean;
var
  OrigPath: string;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', OrigPath) then
  begin
    Result := True;
    exit;
  end;
  Result := Pos(';' + Lowercase(Param) + ';', ';' + Lowercase(OrigPath) + ';') = 0;
end;

procedure AddToUserPath(Dir: string);
var
  OrigPath: string;
begin
  if not NeedsAddPath(Dir) then exit;
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', OrigPath) then
    OrigPath := '';
  if (OrigPath <> '') and (OrigPath[Length(OrigPath)] <> ';') then
    OrigPath := OrigPath + ';';
  RegWriteExpandStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', OrigPath + Dir);
end;

procedure RemoveFromUserPath(Dir: string);
var
  OrigPath, Target, Padded: string;
  P: Integer;
begin
  if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', OrigPath) then exit;
  Target := ';' + Lowercase(Dir) + ';';
  Padded := ';' + OrigPath + ';';
  P := Pos(Target, Lowercase(Padded));
  while P > 0 do
  begin
    Delete(Padded, P, Length(Target) - 1);
    P := Pos(Target, Lowercase(Padded));
  end;
  if (Length(Padded) >= 1) and (Padded[1] = ';') then Delete(Padded, 1, 1);
  if (Length(Padded) >= 1) and (Padded[Length(Padded)] = ';') then Delete(Padded, Length(Padded), 1);
  RegWriteExpandStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', Padded);
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if (CurStep = ssPostInstall) then
  begin
    // Remove legacy z-pad.exe App Path alias so "zp" is the sole CLI command.
    RegDeleteKeyIncludingSubkeys(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\App Paths\z-pad.exe');
    if WizardIsTaskSelected('addtopath') then
      AddToUserPath(ExpandConstant('{app}'));
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'ZPad');
    RemoveFromUserPath(ExpandConstant('{app}'));
  end;
end;
