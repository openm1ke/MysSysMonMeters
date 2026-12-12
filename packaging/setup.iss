[Setup]
AppId=MySysMonMeters
AppName=MySysMon Meters
AppVersion={#Version}
AppPublisher=openm1ke
AppPublisherURL=https://github.com/openm1ke/MysSysMonMeters
DefaultDirName={localappdata}\Programs\MySysMon Meters
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
MinVersion=10.0.17763
ArchitecturesAllowed={#Allowed}
#if Arch != "x86"
ArchitecturesInstallIn64BitMode={#Allowed}
#endif
OutputDir={#Output}
OutputBaseFilename=MySysMonMeters-{#Version}-{#Arch}-Setup
SetupIconFile={#Icon}
UninstallDisplayIcon={app}\rust_taskbar_monitor.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
AppMutex=Local\RustTaskbarMonitor
CloseApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "russian"; MessagesFile: "compiler:Languages\Russian.isl"

[Files]
Source: "{#Binary}"; DestDir: "{app}"; Flags: ignoreversion

[Icons]
Name: "{userprograms}\MySysMon Meters"; Filename: "{app}\rust_taskbar_monitor.exe"

[Run]
Filename: "{app}\rust_taskbar_monitor.exe"; Description: "{cm:LaunchProgram,MySysMon Meters}"; Flags: nowait postinstall skipifsilent

[Code]
procedure CurUninstallStepChanged(Step: TUninstallStep);
var
  Value: String;
begin
  if (Step = usUninstall) and
     RegQueryStringValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'RustTaskbarMonitor', Value) and
     (CompareText(Value, '"' + ExpandConstant('{app}\rust_taskbar_monitor.exe') + '"') = 0) then
    RegDeleteValue(HKCU, 'Software\Microsoft\Windows\CurrentVersion\Run', 'RustTaskbarMonitor');
end;
