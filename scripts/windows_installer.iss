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
ChangesEnvironment=yes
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
Name: "addtopath"; Description: "Add dj-brain CLI/MCP binary to user PATH (no Admin required)"; GroupDescription: "{cm:AdditionalIcons}"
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

[Code]
function NormalizeDir(const S: String): String;
begin
  Result := UpperCase(RemoveBackslashUnlessRoot(RemoveQuotes(Trim(S))));
end;

function PathContainsExact(const PathVal, Entry: String): Boolean;
var
  Rem, Seg, Target: String;
  P: Integer;
begin
  Result := False;
  Target := NormalizeDir(Entry);
  Rem := PathVal;
  while Rem <> '' do
  begin
    P := Pos(';', Rem);
    if P > 0 then
    begin
      Seg := Copy(Rem, 1, P - 1);
      Delete(Rem, 1, P);
    end
    else
    begin
      Seg := Rem;
      Rem := '';
    end;
    if (Seg <> '') and (NormalizeDir(Seg) = Target) then
    begin
      Result := True;
      Exit;
    end;
  end;
end;

function RemoveExactFromPath(const PathVal, Entry: String): String;
var
  Rem, Seg, Target, OutPath: String;
  P: Integer;
begin
  Target := NormalizeDir(Entry);
  Rem := PathVal;
  OutPath := '';
  while Rem <> '' do
  begin
    P := Pos(';', Rem);
    if P > 0 then
    begin
      Seg := Copy(Rem, 1, P - 1);
      Delete(Rem, 1, P);
    end
    else
    begin
      Seg := Rem;
      Rem := '';
    end;
    if (Trim(Seg) <> '') and (NormalizeDir(Seg) <> Target) then
    begin
      if OutPath = '' then
        OutPath := Seg
      else
        OutPath := OutPath + ';' + Seg;
    end;
  end;
  Result := OutPath;
end;

procedure CurStepChanged(CurStep: TSetupStep);
var
  OrigPath, AppDir: String;
begin
  if (CurStep = ssPostInstall) and WizardIsTaskSelected('addtopath') then
  begin
    AppDir := ExpandConstant('{app}');
    if RegValueExists(HKEY_CURRENT_USER, 'Environment', 'Path') then
    begin
      if not RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', OrigPath) then
        Exit;
    end
    else
      OrigPath := '';
    if not PathContainsExact(OrigPath, AppDir) then
    begin
      if OrigPath = '' then
        OrigPath := AppDir
      else if OrigPath[Length(OrigPath)] = ';' then
        OrigPath := OrigPath + AppDir
      else
        OrigPath := OrigPath + ';' + AppDir;
      RegWriteExpandStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', OrigPath);
    end;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  OrigPath, UpdatedPath, AppDir: String;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    AppDir := ExpandConstant('{app}');
    if RegQueryStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', OrigPath) then
    begin
      if PathContainsExact(OrigPath, AppDir) then
      begin
        UpdatedPath := RemoveExactFromPath(OrigPath, AppDir);
        RegWriteExpandStringValue(HKEY_CURRENT_USER, 'Environment', 'Path', UpdatedPath);
      end;
    end;
  end;
end;
