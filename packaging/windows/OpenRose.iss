; The Windows installer around the directory `nsh package --target windows` writes.
; .github/workflows/build.yml compiles it with
;   ISCC /DAppVersion=<version> /DFileVersion=<X.Y.Z.build> /DSourceDir=<app\.nsh\out\OpenRose> /O<dir> /F<name> OpenRose.iss
; AppVersion is the full version (0.3.0-beta.1, 0.3.1-dev.200+g1a2b3c4), which Windows shows as the
; installed version; FileVersion is the numbers only that the setup program's version resource
; takes, as nsh writes into OpenRose.exe: the version's X.Y.Z and the build number.

#ifndef AppVersion
  #define AppVersion "0.0.0"
#endif
#ifndef FileVersion
  #define FileVersion "0.0.0.0"
#endif
#ifndef SourceDir
  #error Pass /DSourceDir=<the packaged OpenRose directory>
#endif

[Setup]
; Never change AppId: upgrades and the uninstaller find the installed app by it.
AppId={{3B47DC49-125C-4DA6-8D6B-A8835CCA7AF5}
AppName=OpenRose
AppVersion={#AppVersion}
AppVerName=OpenRose {#AppVersion}
VersionInfoVersion={#FileVersion}
VersionInfoProductTextVersion={#AppVersion}
AppPublisher=OpenRose
AppPublisherURL=https://github.com/DOHEX/OpenRose
AppSupportURL=https://github.com/DOHEX/OpenRose/issues
DefaultDirName={autopf}\OpenRose
DefaultGroupName=OpenRose
DisableProgramGroupPage=yes
; Per-user by default, so no administrator rights are needed; the dialog offers all users.
PrivilegesRequired=lowest
PrivilegesRequiredOverridesAllowed=dialog
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
MinVersion=10.0.17763
LicenseFile=..\..\LICENSE
SetupIconFile={#SourceDir}\nsh\icon.ico
UninstallDisplayIcon={app}\OpenRose.exe
; OpenRose keeps running in the tray: ask to close it before replacing its files.
CloseApplications=yes
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
OutputBaseFilename=OpenRose-setup

[Languages]
Name: "en"; MessagesFile: "compiler:Default.isl"
#if FileExists(AddBackslash(CompilerPath) + "Languages\ChineseSimplified.isl")
Name: "zh"; MessagesFile: "compiler:Languages\ChineseSimplified.isl"
#endif

[Tasks]
Name: "desktopicon"; Description: "{cm:CreateDesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked

[Files]
Source: "{#SourceDir}\*"; DestDir: "{app}"; Flags: ignoreversion recursesubdirs createallsubdirs

[Icons]
Name: "{autoprograms}\OpenRose"; Filename: "{app}\OpenRose.exe"
Name: "{autodesktop}\OpenRose"; Filename: "{app}\OpenRose.exe"; Tasks: desktopicon

[Run]
Filename: "{app}\OpenRose.exe"; Description: "{cm:LaunchProgram,OpenRose}"; Flags: nowait postinstall skipifsilent
