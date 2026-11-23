; PrivacyForge installer (Inno Setup 6). Per-user: no administrator rights needed
; to install. PrivacyForge itself asks for administrator permission only when
; a machine-wide setting is changed.

#ifndef AppVersion
  #define AppVersion "1.0.0"
#endif
#ifndef TargetDir
  #define TargetDir "..\target"
#endif

[Setup]
AppId={{B3D6F1A2-7C4E-4E9B-9A15-2F8C61D0E7A4}
AppName=PrivacyForge
AppVersion={#AppVersion}
AppVerName=PrivacyForge {#AppVersion}
AppPublisher=Zheer Khalid
AppPublisherURL=https://zheer.dev
AppSupportURL=https://github.com/zheerkhalid/privacyforge
AppUpdatesURL=https://github.com/zheerkhalid/privacyforge/releases
DefaultDirName={autopf}\PrivacyForge
DefaultGroupName=PrivacyForge
DisableProgramGroupPage=yes
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
OutputDir=..\dist
OutputBaseFilename=PrivacyForge-Setup
SetupIconFile={#TargetDir}\privacyforge.ico
UninstallDisplayIcon={app}\PrivacyForge.exe
Compression=lzma2/ultra64
SolidCompression=yes
WizardStyle=modern
LicenseFile=..\LICENSE
VersionInfoVersion={#AppVersion}
VersionInfoCompany=Zheer Khalid (zheer.dev)
VersionInfoDescription=PrivacyForge Setup

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#TargetDir}\release\PrivacyForge.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\LICENSE"; DestDir: "{app}"; DestName: "LICENSE.txt"; Flags: ignoreversion

[Icons]
Name: "{group}\PrivacyForge"; Filename: "{app}\PrivacyForge.exe"
Name: "{group}\Uninstall PrivacyForge"; Filename: "{uninstallexe}"
Name: "{autodesktop}\PrivacyForge"; Filename: "{app}\PrivacyForge.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\PrivacyForge.exe"; Description: "{cm:LaunchProgram,PrivacyForge}"; Flags: nowait postinstall skipifsilent

[Code]
// Uninstalling never changes your Windows settings back: that is what
// "Undo everything" in the app is for. The undo journal in
// %LOCALAPPDATA%\PrivacyForge is kept unless the user says otherwise.
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  DataDir: String;
begin
  if CurUninstallStep = usPostUninstall then
  begin
    DataDir := ExpandConstant('{localappdata}\PrivacyForge');
    if DirExists(DataDir) and not UninstallSilent then
      if MsgBox('Also delete the PrivacyForge undo journal?' + #13#10 + DataDir + #13#10#13#10 +
                'Your Windows settings stay as they are either way. Without the journal, ' +
                'a later PrivacyForge cannot undo the changes made so far.' + #13#10#13#10 +
                'Choose No to keep it.', mbConfirmation, MB_YESNO or MB_DEFBUTTON2) = IDYES then
        DelTree(DataDir, True, True, True);
  end;
end;
