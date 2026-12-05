#ifndef FixtureRoot
  #error FixtureRoot must point at an isolated directory under the workspace tmp directory.
#endif
#define MigrationFixture

[Setup]
AppId=PebrelInstallerMigrationFixture
AppName=Ceteris Installer Helper Fixture
AppVersion=0.0.0
DefaultDirName={#FixtureRoot}
CreateAppDir=no
Uninstallable=no
PrivilegesRequired=lowest
OutputBaseFilename=installer-migration-fixture
Compression=none
SetupLogging=no

[CustomMessages]
OpenInCeterisNextWsl=Open in Pebrel (WSL)
WslMenuConflict=Preserved an edited or foreign submenu: %1.
WslMenuRegistrationFailed=Unable to register the WSL context submenu.

[Code]
#include "..\installer-migration.iss"

var
  Checks: Integer;

procedure Check(Condition: Boolean; Name: string);
begin
  if not Condition then
    RaiseException(Name);
  Checks := Checks + 1;
end;

procedure CheckPlanning;
begin
  Check(PathContainsDirectory('D:\tools;"D:\Programs\Pebrel\";D:\other',
    'd:\programs\pebrel'), 'PATH recognizes quotes, case and trailing slash');
  Check(not PathContainsDirectory('D:\apps\Pebrel-old', 'D:\apps\Pebrel'), 'PATH requires a full entry');
  Check(RemovePathDirectory('D:\tools;d:\apps\NEBULA TERMINAL\;D:\other',
    'D:\apps\Nebula Terminal') = 'D:\tools;D:\other', 'PATH preserves unrelated entries');
  Check(RemovePathDirectory('D:\apps\Nebula Terminal;D:\apps\Nebula Terminal',
    'D:\apps\Nebula Terminal') = '', 'PATH removes duplicate owned entries');
end;

procedure CheckEditedWslVerbs(ShellRoot, Menu, Executable, DirectoryArgument: string;
  Distros: TArrayOfString);
var
  Depth: Integer;
  Verb, Flat, Suffix, Value: string;
  Failed: Boolean;
begin
  Verb := Menu + '\shell\CeterisNextWsl0';
  Flat := ShellRoot + '\CeterisNextWslLegacy';
  for Depth := 0 to 1 do begin
    if Depth = 0 then Suffix := '\Custom' else Suffix := '\command\Custom';
    Check(RegWriteStringValue(HKCU, Verb + Suffix, '', 'keep'), 'seed edited cascade verb');
    Check(RegWriteStringValue(HKCU, Flat + '\command', '',
      '"' + Executable + '" --gpui --shell "wsl:Old" --working-directory "' +
      DirectoryArgument + '"'), 'seed legacy verb');
    Check(RegWriteStringValue(HKCU, Flat + Suffix, '', 'keep'), 'seed edited legacy verb');
    Failed := False;
    try
      RegisterWslContextMenuAt(ShellRoot, Executable, DirectoryArgument, Distros);
    except
      Failed := True;
    end;
    Check(Failed, 'registration must reject an edited WSL verb');
    RemoveOwnedWslContextMenusAt(ShellRoot, Executable);
    Check(RegQueryStringValue(HKCU, Verb + Suffix, '', Value) and (Value = 'keep'),
      'preserve nested user data inside cascading verbs');
    Check(RegQueryStringValue(HKCU, Flat + Suffix, '', Value) and (Value = 'keep'),
      'preserve nested user data inside legacy verbs');
    Check(RegDeleteKeyIncludingSubkeys(HKCU, Verb + Suffix), 'remove cascade fixture edit');
    Check(RegDeleteKeyIncludingSubkeys(HKCU, Flat), 'remove legacy fixture edit');
  end;
end;

procedure CheckContextMenus(Root: string);
var
  RegistryRoot, ShellRoot, Executable, Value, Menu, ForeignCommand: string;
  Distros, Names: TArrayOfString;
  Index: Integer;
  Failed: Boolean;
begin
  RegistryRoot := 'Software\PebrelTestFixtures\' + ExtractFileName(Root);
  Executable := Root + '\Program Files\ceteris.exe';
  ForeignCommand := '"D:\other\ceteris.exe" --gpui --shell "wsl:Other" --working-directory "%1"';
  try
    for Index := 0 to 1 do begin
      ShellRoot := RegistryRoot + '\root' + IntToStr(Index);
      Menu := ShellRoot + '\CeterisNextWslMenu';
      Check(RegWriteStringValue(HKCU, ShellRoot + '\Pebrel\command', '', 'ordinary-open'), 'seed ordinary entry');
      Check(RegWriteStringValue(HKCU, ShellRoot + '\CeterisNextWslForeign\command', '', ForeignCommand), 'seed foreign entry');
      Check(RegWriteStringValue(HKCU, ShellRoot + '\CeterisNextWsl0\command', '',
        '"' + Executable + '" --gpui --shell "wsl:Old" --working-directory "%1"'), 'seed old flat entry');
      SetArrayLength(Distros, 3);
      Distros[0] := 'Debian';
      Distros[1] := 'Ubuntu Test';
      Distros[2] := '开发环境';
      if Index = 0 then Value := '%1' else Value := '%V';
      RegisterWslContextMenuAt(ShellRoot, Executable, Value, Distros);
      Check(not RegKeyExists(HKCU, ShellRoot + '\CeterisNextWsl0'), 'migrate old flat entry');
      Check(RegGetSubkeyNames(HKCU, ShellRoot, Names) and (GetArrayLength(Names) = 3), 'only normal, cascade and foreign roots remain');
      Check(RegGetSubkeyNames(HKCU, Menu + '\shell', Names) and (GetArrayLength(Names) = 3), 'three distros live inside cascade');
      CheckEditedWslVerbs(ShellRoot, Menu, Executable, Value, Distros);
      Check(RegQueryStringValue(HKCU, Menu, 'SubCommands', Value) and (Value = ''), 'enable static cascade');
      Check(RegQueryStringValue(HKCU, Menu + '\shell\CeterisNextWsl1\command', '', Value), 'child command exists');
      if Index = 0 then
        Check(Value = '"' + Executable + '" --gpui --shell "wsl:Ubuntu Test" --working-directory "%1"', 'selected directory argv')
      else
        Check(Value = '"' + Executable + '" --gpui --shell "wsl:Ubuntu Test" --working-directory "%V"', 'background directory argv');
      Check(RegQueryStringValue(HKCU, Menu + '\shell\CeterisNextWsl2', 'MUIVerb', Value) and (Value = '开发环境'), 'Unicode label retained');
      RegisterWslContextMenuAt(ShellRoot, Executable, '%1', Distros);
      Check(RegGetSubkeyNames(HKCU, Menu + '\shell', Names) and (GetArrayLength(Names) = 3), 'repeat registration has no duplicates');
      SetArrayLength(Distros, 1);
      RegisterWslContextMenuAt(ShellRoot, Executable, '%1', Distros);
      Check(RegGetSubkeyNames(HKCU, Menu + '\shell', Names) and (GetArrayLength(Names) = 1), 'removed distros leave no stale entries');
      Check(RegWriteStringValue(HKCU, Menu + '\shell\Custom\command', '', ForeignCommand), 'seed edited submenu');
      Failed := False;
      try
        RegisterWslContextMenuAt(ShellRoot, Executable, '%1', Distros);
      except
        Failed := True;
      end;
      Check(Failed and RegKeyExists(HKCU, Menu + '\shell\Custom'), 'edited submenu is not overwritten');
      RemoveOwnedWslContextMenusAt(ShellRoot, Executable);
      Check(RegKeyExists(HKCU, Menu + '\shell\Custom'), 'uninstall preserves edited subtree');
      Check(RegDeleteKeyIncludingSubkeys(HKCU, Menu + '\shell\Custom'), 'remove fixture edit');
      RemoveOwnedWslContextMenusAt(ShellRoot, 'D:\other\install.exe');
      Check(RegKeyExists(HKCU, Menu), 'other installation cannot remove this menu');
      SetArrayLength(Distros, 0);
      RegisterWslContextMenuAt(ShellRoot, Executable, '%1', Distros);
      Check(not RegKeyExists(HKCU, Menu), 'zero distros removes empty cascade');
      Check(RegQueryStringValue(HKCU, ShellRoot + '\CeterisNextWslForeign\command', '', Value) and (Value = ForeignCommand), 'foreign entry preserved');
      Check(RegQueryStringValue(HKCU, ShellRoot + '\Pebrel\command', '', Value) and (Value = 'ordinary-open'), 'ordinary entry preserved');
    end;
  finally
    RegDeleteKeyIncludingSubkeys(HKCU, RegistryRoot);
  end;
end;

function InitializeSetup: Boolean;
var
  Root, Report: string;
begin
  Root := ExpandConstant('{#FixtureRoot}');
  try
    CheckPlanning;
    CheckContextMenus(Root);
    Report := 'PASS: ' + IntToStr(Checks) + ' install helper checks';
  except
    Report := 'FAIL: ' + GetExceptionMessage;
  end;
  SaveStringToFile(Root + '\result.txt', Report, False);
  Result := False;
end;
