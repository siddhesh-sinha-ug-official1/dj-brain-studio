; DJ Brain Studio — Per-User Windows x64 Installer (Inno Setup 6)
; Zero Admin UAC prompt required; preserves %LOCALAPPDATA%\DJBrainStudio across upgrades/uninstalls.

#ifndef AppVersion
  #define AppVersion "1.0.0"
#endif
#ifndef StageDir
  #error "StageDir must be provided via /DStageDir=<path>"
#endif
#ifndef OutputDir
  #define OutputDir "."
#endif
#ifndef OutputBaseName
  #define OutputBaseName "DJ-Brain-Studio-Windows-x64-Setup"
#endif

[Setup]
AppId={{6D2F9A14-3B8C-4E12-A7C5-90B4D1E3F812}
AppName=DJ Brain Studio
AppVersion={#AppVersion}
VersionInfoVersion={#AppVersion}
AppVerName=DJ Brain Studio {#AppVersion}
AppPublisher=Siddhesh Sinha
AppPublisherURL=https://github.com/siddhesh-sinha-ug-official1/dj-brain-studio
AppSupportURL=https://github.com/siddhesh-sinha-ug-official1/dj-brain-studio/issues
AppUpdatesURL=https://github.com/siddhesh-sinha-ug-official1/dj-brain-studio/releases
AppCopyright=Copyright (C) 2026 Siddhesh Sinha — GNU AGPL-3.0 / Commercial
DefaultDirName={localappdata}\Programs\DJ Brain Studio
DefaultGroupName=DJ Brain Studio
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
AppMutex=Local\DJBrainStudio_SingleInstance_v1
CloseApplications=yes
CloseApplicationsFilter=*.exe,*.dll
RestartApplications=no
LicenseFile=..\LICENSE
SetupIconFile=..\windows\runner\resources\app_icon.ico
UninstallDisplayIcon={app}\dj_brain_studio.exe
UninstallDisplayName=DJ Brain Studio
OutputDir={#OutputDir}
OutputBaseFilename={#OutputBaseName}
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[InstallDelete]
Type: filesandordirs; Name: "{app}\data\flutter_assets"

[Files]
Source: "{#StageDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\DJ Brain Studio"; Filename: "{app}\dj_brain_studio.exe"; WorkingDir: "{app}"
Name: "{autodesktop}\DJ Brain Studio"; Filename: "{app}\dj_brain_studio.exe"; WorkingDir: "{app}"; Tasks: desktopicon

[Run]
Filename: "{app}\dj_brain_studio.exe"; Description: "{cm:LaunchProgram,DJ Brain Studio}"; Flags: nowait postinstall skipifsilent
