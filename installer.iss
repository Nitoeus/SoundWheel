; Built by scripts\package.ps1, which passes the version and the folder with the files.
; The microphone module is installed later from the app, which asks for permission itself.
#ifndef AppVersion
  #error Use scripts\package.ps1
#endif

[Setup]
AppId={{6C1E1B1D-7F0B-4E0C-9C35-2B7B0E5C52A7}
AppName=SoundWheel
AppVersion={#AppVersion}
AppPublisher=Nitoeus
AppPublisherURL=https://github.com/Nitoeus/SoundWheel
DefaultDirName={autopf}\SoundWheel
; For the current user only, so no administrator rights are needed.
PrivilegesRequired=lowest
DisableProgramGroupPage=yes
OutputDir=releases
OutputBaseFilename=SoundWheel-{#AppVersion}-Setup
SetupIconFile=assets\SoundWheel.ico
UninstallDisplayIcon={app}\SoundWheel.exe
Compression=lzma2
SolidCompression=yes
WizardStyle=modern
MinVersion=10.0
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; PrepareToInstall closes it instead, so that the settings are saved.
CloseApplications=no

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "turkish"; MessagesFile: "compiler:Languages\Turkish.isl"

[CustomMessages]
english.StillRuns=SoundWheel did not close. Quit it from its icon next to the clock and try again.
turkish.StillRuns=SoundWheel kapanmadı. Saatin yanındaki simgesinden çıkıp yeniden dene.
english.RemoveModule=Remove the microphone module as well? Windows will ask for permission, and the sound stops for a moment.%n%nWithout SoundWheel the module does nothing.
turkish.RemoveModule=Mikrofon modülü de kaldırılsın mı? Windows izin isteyecek ve ses kısa bir an kesilecek.%n%nSoundWheel olmadan modül bir işe yaramaz.
english.ModuleStays=The microphone module could not be removed. To remove it, install SoundWheel again and open Settings, Microphone.
turkish.ModuleStays=Mikrofon modülü kaldırılamadı. Kaldırmak için SoundWheel'i yeniden kurup Ayarlar, Mikrofon bölümünü aç.

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
; First, because PrepareToInstall already needs it.
Source: "{#SourceDir}\SoundWheel.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#SourceDir}\*"; DestDir: "{app}"; Excludes: "\SoundWheel.exe"; Flags: ignoreversion recursesubdirs

[Icons]
Name: "{autoprograms}\SoundWheel"; Filename: "{app}\SoundWheel.exe"
Name: "{autodesktop}\SoundWheel"; Filename: "{app}\SoundWheel.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\SoundWheel.exe"; Description: "{cm:LaunchProgram,SoundWheel}"; Flags: nowait postinstall skipifsilent
; An update from inside the program runs silently and opens it again.
Filename: "{app}\SoundWheel.exe"; Flags: nowait skipifnotsilent

[Code]
const
  RunKey = 'Software\Microsoft\Windows\CurrentVersion\Run';
  ModuleKey = 'SOFTWARE\Classes\CLSID\{B5C9E2A4-6F1D-4C8B-9A3E-7D2F5E8C1A60}';

function CloseProgram(const Path: String): Boolean;
var
  Code: Integer;
begin
  Result := Exec(Path, '--quit', '', SW_HIDE, ewWaitUntilTerminated, Code) and (Code = 0);
end;

{ Also closes a portable copy, because only one can run. }
function PrepareToInstall(var NeedsRestart: Boolean): String;
begin
  ExtractTemporaryFile('SoundWheel.exe');
  if CloseProgram(ExpandConstant('{tmp}\SoundWheel.exe')) then
    Result := ''
  else
    Result := CustomMessage('StillRuns');
end;

{ Windows would load the module for the microphone even without the program. }
procedure RemoveModule;
var
  Code: Integer;
begin
  if UninstallSilent or not RegKeyExists(HKLM64, ModuleKey) then
    Exit;
  if MsgBox(CustomMessage('RemoveModule'), mbConfirmation, MB_YESNO) <> IDYES then
    Exit;
  if not ShellExec('runas', ExpandConstant('{app}\SoundWheel.exe'), '--apo-uninstall all', '',
    SW_HIDE, ewWaitUntilTerminated, Code) or (Code <> 0) then
    MsgBox(CustomMessage('ModuleStays'), mbError, MB_OK);
end;

{ The setting "Start with Windows" belongs to the program, and another copy may have changed it. }
procedure RemoveAutostart;
var
  Command: String;
begin
  if RegQueryStringValue(HKCU, RunKey, 'SoundWheel', Command)
    and (Pos(Lowercase(ExpandConstant('{app}\')), Lowercase(Command)) > 0) then
    RegDeleteValue(HKCU, RunKey, 'SoundWheel');
end;

function InitializeUninstall: Boolean;
begin
  Result := CloseProgram(ExpandConstant('{app}\SoundWheel.exe'));
  if not Result then
    SuppressibleMsgBox(CustomMessage('StillRuns'), mbError, MB_OK, IDOK);
end;

procedure CurUninstallStepChanged(Step: TUninstallStep);
begin
  if Step = usUninstall then
    RemoveModule;
  if Step = usPostUninstall then
    RemoveAutostart;
end;
