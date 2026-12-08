#ifndef AppVersion
  #define AppVersion "0.2.0"
#endif

[Setup]
AppId={{8C9E5E3A-6D4B-4F2A-9A1D-3B7E8F9C1024}
AppName=Printshot
AppVersion={#AppVersion}
AppVerName=Printshot {#AppVersion}
AppPublisher=Carles
AppPublisherURL=https://github.com/carlesaguilarr/printshot
AppSupportURL=https://github.com/carlesaguilarr/printshot/issues
AppUpdatesURL=https://github.com/carlesaguilarr/printshot/releases
DefaultDirName={autopf}\Printshot
DefaultGroupName=Printshot
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64
ArchitecturesInstallIn64BitMode=x64
SetupIconFile=..\assets\printshot.ico
UninstallDisplayIcon={app}\printshot.exe
UninstallDisplayName=Printshot
LicenseFile=..\LICENSE
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
OutputDir=..\dist
OutputBaseFilename=Printshot-Setup-v{#AppVersion}

[Languages]
Name: "spanish"; MessagesFile: "compiler:Languages\Spanish.isl"
Name: "english"; MessagesFile: "compiler:Default.isl"

[CustomMessages]
spanish.AutoStartTask=Iniciar Printshot automáticamente con Windows
english.AutoStartTask=Start Printshot automatically with Windows
spanish.LaunchAfterInstall=Iniciar Printshot en segundo plano (bandeja del sistema)
english.LaunchAfterInstall=Launch Printshot in the background (system tray)

[Tasks]
Name: "autostart"; Description: "{cm:AutoStartTask}"; GroupDescription: "{cm:AdditionalIcons}"
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "..\target\release\printshot.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\Printshot"; Filename: "{app}\printshot.exe"
Name: "{autodesktop}\Printshot"; Filename: "{app}\printshot.exe"; Tasks: desktopicon

[Registry]
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\Run"; ValueType: string; ValueName: "Printshot"; ValueData: """{app}\printshot.exe"""; Flags: uninsdeletevalue; Tasks: autostart

[Run]
Filename: "{app}\printshot.exe"; Description: "{cm:LaunchAfterInstall}"; Flags: nowait postinstall skipifsilent

[Code]
procedure CloseRunningPrintshot();
var
  ResultCode: Integer;
begin
  Exec('taskkill.exe', '/IM printshot.exe /F', '', SW_HIDE, ewWaitUntilTerminated, ResultCode);
end;

function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  CloseRunningPrintshot();
  Result := '';
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
    CloseRunningPrintshot();
  if CurUninstallStep = usPostUninstall then
    RegDeleteValue(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Run', 'Printshot');
end;
