// Install helpers included by installer.iss: PATH entries and the per WSL distro Explorer
// menus. Ceteris has its own installer identity (AppId, Software\{#ChannelKey}, folder
// Programs\{#InstallDirName}) and migrates nothing: it never looks at, moves or removes
// another product's install. The file keeps its old name so history stays readable; do not
// add migration code back.
#ifndef ExeName
  #define ExeName "ceteris.exe"
#endif
#ifndef ChannelKey
  #define ChannelKey "CeterisNext"
#endif

function NormalizedDirectory(Value: string): string;
begin
  Result := RemoveBackslashUnlessRoot(ExpandFileName(RemoveQuotes(Trim(Value))));
end;

function SameDirectory(Left, Right: string): Boolean;
begin
  Result := CompareText(NormalizedDirectory(Left), NormalizedDirectory(Right)) = 0;
end;

function PathContainsDirectory(Value, Directory: string): Boolean;
var
  Entry: string;
  Separator: Integer;
begin
  Result := False;
  repeat
    Separator := Pos(';', Value);
    if Separator = 0 then
      Separator := Length(Value) + 1;
    Entry := Copy(Value, 1, Separator - 1);
    if (Trim(Entry) <> '') and SameDirectory(Entry, Directory) then begin
      Result := True;
      Exit;
    end;
    Delete(Value, 1, Separator);
  until Value = '';
end;

function RemovePathDirectory(Value, Directory: string): string;
var
  Entry: string;
  Separator: Integer;
  FirstEntry: Boolean;
begin
  Result := '';
  FirstEntry := True;
  repeat
    Separator := Pos(';', Value);
    if Separator = 0 then
      Separator := Length(Value) + 1;
    Entry := Copy(Value, 1, Separator - 1);
    if (Trim(Entry) = '') or not SameDirectory(Entry, Directory) then begin
      if not FirstEntry then
        Result := Result + ';';
      Result := Result + Entry;
      FirstEntry := False;
    end;
    Delete(Value, 1, Separator);
  until Value = '';
end;

{ —— 按 WSL 发行版注册的右键项 ——

  WSL 发行版子菜单按**安装那一刻**机器上的发行版动态生成：
  `Lxss` 里的 `DistributionName` 是唯一真相，枚举口径与 Rust 侧
  `shell_detect::find_wsl_distros` 一致（跳过 `docker-desktop*` 这类 plumbing 发行版）。

  走 `[Code]` 而不是 `[Registry]` 的原因只有一个：键的条数取决于机器上有几个发行版。
  代价是这些键没有 `uninsdeletekey`，卸载由 `RemoveOwnedWslContextMenus` 按名字前缀
  加精确命令与级联菜单归属标记认领后删除。 }

const
  LxssRoot = 'Software\Microsoft\Windows\CurrentVersion\Lxss';

function WslDistroNames: TArrayOfString;
var
  Names: TArrayOfString;
  Index, Count: Integer;
  Name: string;
begin
  SetArrayLength(Result, 0);
  if not RegGetSubkeyNames(HKCU, LxssRoot, Names) then
    Exit;
  SetArrayLength(Result, GetArrayLength(Names));
  Count := 0;
  for Index := 0 to GetArrayLength(Names) - 1 do
    if RegQueryStringValue(HKCU, LxssRoot + '\' + Names[Index], 'DistributionName', Name) then
      if (Name <> '') and (Pos('docker-desktop', Lowercase(Name)) <> 1) then begin
        Result[Count] := Name;
        Count := Count + 1;
      end;
  SetArrayLength(Result, Count);
end;

{ WSL 右键项按精确可执行文件前缀归属；级联菜单还校验所有子项，保留用户编辑。
  发行版移除后，下次安装重建菜单时不留下旧项。 }
function IsOwnedWslCommand(Command, Executable: string): Boolean;
var
  Prefix: string;
begin
  Prefix := '"' + Executable + '" --gpui --shell "wsl:';
  Result := CompareText(Copy(Command, 1, Length(Prefix)), Prefix) = 0;
end;

function IsSingleCommandVerb(Key: string): Boolean;
var
  Children: TArrayOfString;
begin
  Result := RegGetSubkeyNames(HKCU, Key, Children);
  if Result then
    Result := (GetArrayLength(Children) = 1) and
      (CompareText(Children[0], 'command') = 0);
  if Result then
    Result := RegGetSubkeyNames(HKCU, Key + '\command', Children) and
      (GetArrayLength(Children) = 0);
end;

function IsOwnedWslVerb(Key, Executable: string): Boolean;
var
  Command: string;
begin
  Result := IsSingleCommandVerb(Key) and
    RegQueryStringValue(HKCU, Key + '\command', '', Command) and
    IsOwnedWslCommand(Command, Executable);
end;

function IsOwnedWslMenu(Key, Executable: string): Boolean;
var
  Owner: string;
  Children, Subkeys: TArrayOfString;
  Index: Integer;
begin
  Result := False;
  if not RegQueryStringValue(HKCU, Key, 'PebrelOwner', Owner) or
    (CompareText(Owner, Executable) <> 0) then
    Exit;
  if not RegGetSubkeyNames(HKCU, Key, Subkeys) then
    Exit;
  for Index := 0 to GetArrayLength(Subkeys) - 1 do
    if CompareText(Subkeys[Index], 'shell') <> 0 then
      Exit;
  if GetArrayLength(Subkeys) > 0 then begin
    if not RegGetSubkeyNames(HKCU, Key + '\shell', Children) then
      Exit;
    for Index := 0 to GetArrayLength(Children) - 1 do begin
      if not IsOwnedWslVerb(Key + '\shell\' + Children[Index], Executable) then
        Exit;
    end;
  end;
  Result := True;
end;

procedure RemoveOwnedWslContextMenusAt(Root, Executable: string);
var
  Key: string;
  Names: TArrayOfString;
  NameIndex: Integer;
begin
  if RegGetSubkeyNames(HKCU, Root, Names) then
    for NameIndex := 0 to GetArrayLength(Names) - 1 do
      if Pos('{#ChannelKey}Wsl', Names[NameIndex]) = 1 then begin
        Key := Root + '\' + Names[NameIndex];
        if IsOwnedWslMenu(Key, Executable) or IsOwnedWslVerb(Key, Executable) then
          if not RegDeleteKeyIncludingSubkeys(HKCU, Key) then
            RaiseException('Unable to remove an owned WSL context menu: ' + Key);
      end;
end;

procedure RemoveOwnedWslContextMenus;
var
  Roots: array[0..1] of string;
  Index: Integer;
begin
  Roots[0] := 'Software\Classes\Directory\shell';
  Roots[1] := 'Software\Classes\Directory\Background\shell';
  for Index := 0 to 1 do
    RemoveOwnedWslContextMenusAt(Roots[Index], ExpandConstant('{app}\{#ExeName}'));
end;

procedure RegisterWslContextMenuAt(Root, Executable, DirectoryArgument: string;
  Distros: TArrayOfString);
var
  Index: Integer;
  Distro, Verb, Command, Key, Menu: string;
begin
  Menu := Root + '\{#ChannelKey}WslMenu';
  { Never overwrite an unknown installation or an edited submenu. }
  if RegKeyExists(HKCU, Menu) and not IsOwnedWslMenu(Menu, Executable) then
    RaiseException(FmtMessage(CustomMessage('WslMenuConflict'), [Menu]));
  RemoveOwnedWslContextMenusAt(Root, Executable);
  if GetArrayLength(Distros) = 0 then
    Exit;
  if not RegWriteStringValue(HKCU, Menu, 'MUIVerb', CustomMessage('OpenInPebrelWsl')) or
    not RegWriteStringValue(HKCU, Menu, 'Icon', Executable + ',0') or
    not RegWriteStringValue(HKCU, Menu, 'SubCommands', '') or
    not RegWriteStringValue(HKCU, Menu, 'PebrelOwner', Executable) then
    RaiseException(CustomMessage('WslMenuRegistrationFailed'));
  for Index := 0 to GetArrayLength(Distros) - 1 do begin
    Distro := Distros[Index];
    { 键名用序号而不是发行版名：注册表键名里带空格与非 ASCII 只会给自己找麻烦，
      何况我们靠前缀认领。 }
    Verb := '{#ChannelKey}Wsl' + IntToStr(Index);
    { `--shell` 必须排在 `--working-directory` 之前：盘根（`D:\`）时后者的收尾
      反斜杠会吃掉它的收尾引号，并把后面整段并进同一个参数（issue #36 的另一面），
      顺序写反会静默开出一个既没有 cwd、也没用上指定发行版的标签。 }
    Command := '"' + Executable + '" --gpui --shell "wsl:' + Distro + '" --working-directory ';
    Key := Menu + '\shell\' + Verb;
    if not RegWriteStringValue(HKCU, Key, 'MUIVerb', Distro) or
      not RegWriteStringValue(HKCU, Key, 'Icon', Executable + ',0') or
      not RegWriteStringValue(HKCU, Key + '\command', '', Command + '"' + DirectoryArgument + '"') then
      RaiseException('Unable to register the WSL context menu for ' + Distro + '.');
  end;
end;

procedure RegisterWslContextMenus;
var
  Distros: TArrayOfString;
  Executable: string;
begin
  Distros := WslDistroNames;
  Executable := ExpandConstant('{app}\{#ExeName}');
  RegisterWslContextMenuAt('Software\Classes\Directory\shell', Executable, '%1', Distros);
  RegisterWslContextMenuAt('Software\Classes\Directory\Background\shell', Executable, '%V', Distros);
end;

#ifndef MigrationFixture
procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep <> ssPostInstall then
    Exit;
  { 菜单项取决于本机装了哪些 WSL 发行版，装完就要做。 }
  RegisterWslContextMenus;
end;
#endif
