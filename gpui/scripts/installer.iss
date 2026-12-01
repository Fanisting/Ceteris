#ifndef AppVersion
  #define AppVersion "0.5.0"
#endif

#ifndef NumericVersion
  #define NumericVersion "0.5.0.0"
#endif

#ifndef Configuration
  #define Configuration "release"
#endif

#ifndef Channel
  #define Channel "stable"
#endif

; Per channel identity (release-channels): stable, beta and dev install side by side.
; Keep in step with pebrel_settings/src/channel.rs (exe_name, cli_name, package_brand,
; registry_key, windows_app_id, display_name) and scripts/channel.ps1; the test in
; pebrel_app/src/ceteris/channel.rs checks them. InstallDirName is the default folder under
; %LOCALAPPDATA%\Programs (installer-migration.iss).
#if Channel == "stable"
  #define ChannelAppId "{{FEF1D54D-958C-49F7-A85C-F311431FB28A}"
  #define ChannelName "Ceteris"
  #define ChannelBrand "Ceteris"
  #define ExeName "ceteris.exe"
  #define CliName "ceteris.com"
  #define ChannelAppUserModelId "com.fanisting.ceteris.next"
  #define ChannelKey "CeterisNext"
  #define InstallDirName "Pebrel"
#elif Channel == "beta"
  #define ChannelAppId "{{DC25EE3F-9CF0-4DF2-A062-1B922BBE41D1}"
  #define ChannelName "Ceteris Beta"
  #define ChannelBrand "CeterisBeta"
  #define ExeName "ceteris-beta.exe"
  #define CliName "ceteris-beta.com"
  #define ChannelAppUserModelId "com.fanisting.ceteris.next.beta"
  #define ChannelKey "CeterisNextBeta"
  #define InstallDirName "CeterisBeta"
#elif Channel == "dev"
  #define ChannelAppId "{{65D81EF2-C3D8-4D7F-9FDB-3ADC9F62FA54}"
  #define ChannelName "Ceteris (dev)"
  #define ChannelBrand "CeterisDev"
  #define ExeName "ceteris-dev.exe"
  #define CliName "ceteris-dev.com"
  #define ChannelAppUserModelId "com.fanisting.ceteris.next.dev"
  #define ChannelKey "CeterisNextDev"
  #define InstallDirName "CeterisDev"
#else
  #error Channel must be stable, beta or dev; pass /DChannel=<name> (scripts/build-installer.ps1 -Channel)
#endif

#ifndef PackageBrand
  #define PackageBrand ChannelBrand
#endif

#ifndef Architecture
  #define Architecture "x64"
#endif

#define RepoRoot ".."
#ifndef BuildRoot
  #define BuildRoot RepoRoot + "\target\" + Configuration
#endif

[Setup]
#ifdef AcceptanceFixture
AppId={{A0D4366D-C6E3-4C6C-8CEB-6159EBED3224}
AppName=Ceteris Update Acceptance
AppVerName=Ceteris Update Acceptance {#AppVersion}
#else
AppId={#ChannelAppId}
AppName={#ChannelName}
AppVerName={#ChannelName} {#AppVersion}
#endif
AppVersion={#AppVersion}
AppPublisher=Fanisting
AppPublisherURL=https://github.com/Fanisting/Ceteris
AppSupportURL=https://github.com/Fanisting/Ceteris/issues
AppUpdatesURL=https://github.com/Fanisting/Ceteris/releases
VersionInfoVersion={#NumericVersion}
VersionInfoTextVersion={#AppVersion}
VersionInfoCompany=Fanisting
VersionInfoDescription=Ceteris Installer
VersionInfoProductName={#ChannelName}
VersionInfoProductVersion={#NumericVersion}
VersionInfoProductTextVersion={#AppVersion}
DefaultDirName={code:DefaultInstallDir}
UsePreviousAppDir=yes
DefaultGroupName={#ChannelName}
UsePreviousGroup=no
DisableProgramGroupPage=yes
DisableWelcomePage=no
DisableDirPage=no
DisableReadyPage=no
PrivilegesRequired=lowest
#if Architecture == "arm64"
ArchitecturesAllowed=arm64
#else
ArchitecturesAllowed=x64compatible
#endif
MinVersion=10.0.17763
LicenseFile={#RepoRoot}\LICENSE
SetupIconFile={#RepoRoot}\pebrel_app\windows\ceteris.ico
UninstallDisplayIcon={app}\{#ExeName}
OutputDir={#RepoRoot}\dist
OutputBaseFilename={#PackageBrand}-v{#AppVersion}-windows-{#Architecture}-setup
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
CloseApplications=yes
RestartApplications=no
RestartIfNeededByRun=no
SetupLogging=yes
ChangesEnvironment=yes
ShowLanguageDialog=auto

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"
Name: "chinesesimplified"; MessagesFile: "{#RepoRoot}\target\installer-tools\ChineseSimplified.isl"

[CustomMessages]
english.DesktopIcon=Create a desktop shortcut
english.AutoStart=Start {#ChannelName} when I sign in to Windows
english.InstallFont=Install Maple Mono font for the current user
english.AddToPath=Add {#ChannelName} to the user PATH
english.OpenInPebrel=Open in {#ChannelName}
english.OpenInPebrelWsl=Open in {#ChannelName} (WSL)
english.WslMenuConflict=An existing WSL submenu belongs to another installation or was edited, so it was preserved: %1.
english.WslMenuRegistrationFailed=Unable to register the WSL context submenu.
english.LaunchProgram=Launch {#ChannelName}
english.LaunchEnvironmentFailed=Unable to update the environment for launching {#ChannelName}: %1.
english.UninstallProgram=Uninstall {#ChannelName}
english.CloseLegacyProgram=Close the application at %1, then retry the installation.
english.MigrationFailed={#ChannelName} was installed, but the old installation could not be completely migrated: %1. Close the old application and run this installer again. Your other files and configuration were preserved.
english.MigrationPreflightFailed=Unable to check the previous installation: %1. Installation has not started.
english.RemovePathFailed=Unable to remove the {#ChannelName} installation directory from PATH.
chinesesimplified.DesktopIcon=创建桌面快捷方式
chinesesimplified.AutoStart=登录 Windows 后启动 {#ChannelName}
chinesesimplified.InstallFont=为当前用户安装 Maple Mono 字体
chinesesimplified.AddToPath=将 {#ChannelName} 添加到当前用户 PATH
chinesesimplified.OpenInPebrel=在 {#ChannelName} 中打开
chinesesimplified.OpenInPebrelWsl=在 {#ChannelName} 中打开（WSL）
chinesesimplified.WslMenuConflict=现有 WSL 子菜单属于其他安装或已被修改，因此已保留：%1。
chinesesimplified.WslMenuRegistrationFailed=无法注册 WSL 右键子菜单。
chinesesimplified.LaunchProgram=启动 {#ChannelName}
chinesesimplified.LaunchEnvironmentFailed=无法更新启动 {#ChannelName} 所需的环境：%1。
chinesesimplified.UninstallProgram=卸载 {#ChannelName}
chinesesimplified.CloseLegacyProgram=请关闭 %1 中运行的程序，然后重试安装。
chinesesimplified.MigrationFailed={#ChannelName} 已安装，但旧安装未能完全迁移：%1。请关闭旧程序后重新运行此安装器。其他文件和配置已保留。
chinesesimplified.MigrationPreflightFailed=无法检查旧安装：%1。尚未开始安装。
chinesesimplified.RemovePathFailed=无法从 PATH 中移除 {#ChannelName} 安装目录。

[Tasks]
#ifndef AcceptanceFixture
Name: "installfont"; Description: "{cm:InstallFont}"
Name: "addtopath"; Description: "{cm:AddToPath}"
Name: "desktopicon"; Description: "{cm:DesktopIcon}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
Name: "autostart"; Description: "{cm:AutoStart}"; GroupDescription: "{cm:AdditionalIcons}"; Flags: unchecked
#endif

[Files]
Source: "{#BuildRoot}\ceteris-cli.exe"; DestDir: "{app}"; DestName: "{#CliName}"; Flags: ignoreversion
Source: "{#BuildRoot}\ceteris.exe"; DestDir: "{app}"; DestName: "{#ExeName}"; Flags: ignoreversion
Source: "{#RepoRoot}\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\README.zh-CN.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#BuildRoot}\ceteris-hook.exe"; DestDir: "{app}\runtime"; Flags: ignoreversion
Source: "{#BuildRoot}\ceteris-mcp.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "{#RepoRoot}\extensions\.claude-plugin\marketplace.json"; DestDir: "{app}\extensions\.claude-plugin"; Flags: ignoreversion
Source: "{#RepoRoot}\extensions\ceteris-next-tabs\.claude-plugin\plugin.json"; DestDir: "{app}\extensions\ceteris-next-tabs\.claude-plugin"; Flags: ignoreversion
Source: "{#RepoRoot}\extensions\ceteris-next-tabs\.mcp.json"; DestDir: "{app}\extensions\ceteris-next-tabs"; Flags: ignoreversion
Source: "{#RepoRoot}\extensions\ceteris-next-tabs\hooks\hooks.json"; DestDir: "{app}\extensions\ceteris-next-tabs\hooks"; Flags: ignoreversion
Source: "{#RepoRoot}\extensions\ceteris-next-tabs\codex-config.toml"; DestDir: "{app}\extensions\ceteris-next-tabs"; Flags: ignoreversion
Source: "{#RepoRoot}\extensions\ceteris-next-tabs\README.md"; DestDir: "{app}\extensions\ceteris-next-tabs"; Flags: ignoreversion
Source: "{#BuildRoot}\conpty.dll"; DestDir: "{app}\runtime"; Flags: ignoreversion
Source: "{#BuildRoot}\OpenConsole.exe"; DestDir: "{app}\runtime"; Flags: ignoreversion
Source: "{#RepoRoot}\assets\fonts\MapleMonoNormal-NF-CN-Regular.ttf"; DestDir: "{app}\fonts"; Flags: ignoreversion
#ifndef AcceptanceFixture
Source: "{#RepoRoot}\assets\fonts\MapleMonoNormal-NF-CN-Regular.ttf"; DestDir: "{autofonts}"; FontInstall: "Maple Mono Normal NF CN"; Tasks: installfont; Flags: onlyifdoesntexist uninsneveruninstall
#endif
Source: "{#RepoRoot}\CHANGELOG.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "{#RepoRoot}\INSTALL.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "{#RepoRoot}\docs\lua-configuration.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "{#RepoRoot}\docs\runtime-control-api.md"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "{#RepoRoot}\docs\runtime-api-v1.schema.json"; DestDir: "{app}\docs"; Flags: ignoreversion
Source: "{#RepoRoot}\docs\skills\ceteris-runtime\SKILL.md"; DestDir: "{app}\skills\ceteris-runtime"; Flags: ignoreversion
Source: "{#RepoRoot}\docs\skills\ceteris-runtime\agents\openai.yaml"; DestDir: "{app}\skills\ceteris-runtime\agents"; Flags: ignoreversion
Source: "{#RepoRoot}\LICENSE"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "{#RepoRoot}\licenses\LICENSE-LUA"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "{#RepoRoot}\licenses\LICENSE-MLUA"; DestDir: "{app}\licenses"; Flags: ignoreversion
Source: "{#RepoRoot}\THIRD-PARTY-NOTICES"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
#ifndef AcceptanceFixture
Name: "{group}\{#ChannelName}"; Filename: "{app}\{#ExeName}"; Parameters: "--gpui"; WorkingDir: "{%USERPROFILE}"; AppUserModelID: "{#ChannelAppUserModelId}"
Name: "{group}\{cm:UninstallProgram}"; Filename: "{uninstallexe}"
Name: "{autodesktop}\{#ChannelName}"; Filename: "{app}\{#ExeName}"; Parameters: "--gpui"; WorkingDir: "{%USERPROFILE}"; AppUserModelID: "{#ChannelAppUserModelId}"; Tasks: desktopicon
Name: "{userstartup}\{#ChannelName}"; Filename: "{app}\{#ExeName}"; Parameters: "--gpui --launched-at-login"; WorkingDir: "{%USERPROFILE}"; AppUserModelID: "{#ChannelAppUserModelId}"; Tasks: autostart
#endif

[Registry]
#ifndef AcceptanceFixture
Root: HKCU; Subkey: "Software\{#ChannelKey}"; ValueType: dword; ValueName: "InstallerAddedToPath"; ValueData: "1"; Tasks: addtopath; Check: NeedsAddToPath; Flags: uninsdeletevalue uninsdeletekeyifempty
Root: HKCU; Subkey: "Environment"; ValueType: expandsz; ValueName: "Path"; ValueData: "{olddata};{app}"; Tasks: addtopath; Check: NeedsAddToPath; Flags: preservestringtype
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#ExeName}"; ValueType: string; ValueName: ""; ValueData: "{app}\{#ExeName}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Microsoft\Windows\CurrentVersion\App Paths\{#ExeName}"; ValueType: string; ValueName: "Path"; ValueData: "{app}"
; 目录背景使用 %V，选中的目录对象使用 %1；两者必须由 Explorer 展开后再交给 CLI。
; 每个动词使用独立的应用子键，卸载时只删除 Ceteris 自己注册的菜单。
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\{#ChannelKey}"; ValueType: string; ValueName: "MUIVerb"; ValueData: "{cm:OpenInPebrel}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\{#ChannelKey}"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\{#ExeName},0"
Root: HKCU; Subkey: "Software\Classes\Directory\Background\shell\{#ChannelKey}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#ExeName}"" --gpui --working-directory ""%V"""
Root: HKCU; Subkey: "Software\Classes\Directory\shell\{#ChannelKey}"; ValueType: string; ValueName: "MUIVerb"; ValueData: "{cm:OpenInPebrel}"; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\Directory\shell\{#ChannelKey}"; ValueType: string; ValueName: "Icon"; ValueData: "{app}\{#ExeName},0"
Root: HKCU; Subkey: "Software\Classes\Directory\shell\{#ChannelKey}\command"; ValueType: string; ValueName: ""; ValueData: """{app}\{#ExeName}"" --gpui --working-directory ""%1"""
#endif

[Run]
Filename: "{app}\{#ExeName}"; Parameters: "{code:PebrelLaunchParameters}"; Description: "{cm:LaunchProgram}"; WorkingDir: "{%USERPROFILE}"; Flags: nowait postinstall skipifsilent; AfterInstall: RestorePebrelLaunchEnvironment

[UninstallRun]
#ifndef AcceptanceFixture
; 必须在 Inno 删除 ceteris.exe 前调用应用自己的结构化清理逻辑，避免直接改写用户配置。
Filename: "{app}\{#ExeName}"; Parameters: "setup-ai --remove"; WorkingDir: "{app}"; RunOnceId: "RemovePebrelAiHooks"; Flags: runhidden skipifdoesntexist
#endif

[Code]
#include "installer-migration.iss"
#include "installer-launch.iss"

function NeedsAddToPath: Boolean;
var
  ExistingPath: string;
begin
  ExistingPath := '';
  Result := True;
  if RegQueryStringValue(HKCU, 'Environment', 'Path', ExistingPath) then
    Result := not PathContainsDirectory(ExistingPath, ExpandConstant('{app}'));
end;

#ifndef AcceptanceFixture
procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
var
  ExistingPath: string;
begin
  if CurUninstallStep <> usUninstall then
    Exit;

  { WSL 右键项是 [Code] 动态写的、没有 uninsdeletekey，必须自己认领删除；
    这一步排在 PATH 那段的早退之前——两条互不依赖。 }
  RemoveOwnedWslContextMenus;

  if not RegValueExists(HKCU, 'Software\{#ChannelKey}', 'InstallerAddedToPath') then
    Exit;

  ExistingPath := '';
  if RegQueryStringValue(HKCU, 'Environment', 'Path', ExistingPath) and
    not RegWriteExpandStringValue(HKCU, 'Environment', 'Path',
      RemovePathDirectory(ExistingPath, ExpandConstant('{app}'))) then
    RaiseException(CustomMessage('RemovePathFailed'));
  if not RegDeleteValue(HKCU, 'Software\{#ChannelKey}', 'InstallerAddedToPath') then
    RaiseException(CustomMessage('RemovePathFailed'));
  RegDeleteKeyIfEmpty(HKCU, 'Software\{#ChannelKey}');
end;
#endif
