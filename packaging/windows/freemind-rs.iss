; freemind-rs — Windows 按用户（免管理员）安装包脚本（Inno Setup 6.3+，CI 固定使用 6.7.3）。
;
; 设计与边界（T81）：
;   * 仅按当前用户安装到 %LOCALAPPDATA%\Programs\freemind-rs，不写 HKLM，不需要管理员权限；
;   * 保留便携 zip 资产，本安装包是额外可选项；
;   * .mm 关联是可选任务（默认不勾选）：只登记 HKCU 下的 ProgID 与“打开方式”；
;     仅当系统当前没有 .mm 默认程序（且没有 UserChoice）时才把默认指向本程序，
;     已有默认程序时绝不覆盖，卸载时只撤销本程序自己写入的默认值；
;   * 升级沿用同一 AppId 与安装目录；不读写 %APPDATA%\freemind-rs 与用户地图文档；
;   * 卸载只移除本安装器安装的程序文件、快捷方式、卸载项与关联登记，不删除用户数据；
;   * 本安装包与其中的 freemind-rs.exe 均未签名，需在发布说明中如实标注。
;
; 版本号由构建脚本从 Cargo.toml 读取后通过 /DAppVersion=... 传入，不在脚本里硬编码；
; 仅用于本地升级路径验证的测试构建才由 test-installer.ps1 显式覆盖版本。

#ifndef AppVersion
  #error "AppVersion 未定义：请通过 packaging/windows/build-installer.ps1 构建（从 Cargo.toml 读取版本）"
#endif
#ifndef AppVersionNumeric
  #error "AppVersionNumeric 未定义：请通过 packaging/windows/build-installer.ps1 构建"
#endif
#ifndef OutputDir
  #define OutputDir "..\.."
#endif

[Setup]
; 固定 AppId 让不同版本识别为同一应用的升级，而不是并存安装。
AppId={{A5B7C30E-56BD-4B3A-8343-306C750F74D0}
AppName=freemind-rs
AppVersion={#AppVersion}
AppVerName=freemind-rs {#AppVersion}
AppPublisher=jjoji9600-lang
AppPublisherURL=https://github.com/jjoji9600-lang/freemind-rs
AppSupportURL=https://github.com/jjoji9600-lang/freemind-rs/issues
AppUpdatesURL=https://github.com/jjoji9600-lang/freemind-rs/releases
DefaultDirName={localappdata}\Programs\freemind-rs
DefaultGroupName=freemind-rs
DisableProgramGroupPage=yes
AllowNoIcons=yes
; 按用户安装：不需要管理员权限，也不提供“为所有用户安装”的提权选项。
PrivilegesRequired=lowest
ArchitecturesAllowed=x64compatible
ArchitecturesInstallIn64BitMode=x64compatible
; 升级时沿用旧安装目录、程序组与任务选择（可取消 .mm 关联）。
UsePreviousAppDir=yes
UsePreviousGroup=yes
UsePreviousTasks=yes
; 关联登记放在 HKCU；通知资源管理器刷新文件关联显示。
ChangesAssociations=yes
; 安装/升级时若程序正在运行，先请求关闭以便替换 exe；不自动重启。
CloseApplications=yes
RestartApplications=no
OutputDir={#OutputDir}
OutputBaseFilename=freemind-rs-{#AppVersion}-windows-x86_64-setup
UninstallDisplayName=freemind-rs {#AppVersion}
UninstallDisplayIcon={app}\freemind-rs.exe
; 安装包自身使用与 freemind-rs.exe 相同的应用图标；快捷方式显式指定 exe 图标。
SetupIconFile=..\..\assets\app-icon.ico
Compression=lzma2/max
SolidCompression=yes
WizardStyle=modern
LicenseFile=..\..\LICENSE
VersionInfoVersion={#AppVersionNumeric}
VersionInfoProductName=freemind-rs
VersionInfoProductVersion={#AppVersion}
VersionInfoDescription=freemind-rs Windows installer
VersionInfoCompany=freemind-rs
VersionInfoCopyright=MIT License Copyright (c) 2026 jjoji9600-lang

[Languages]
Name: "english"; MessagesFile: "compiler:Default.isl"

[Tasks]
; 两个任务都默认不勾选：安装程序不主动改桌面与文件关联。
Name: "desktopicon"; Description: "创建桌面快捷方式"; GroupDescription: "附加任务（可选）:"; Flags: unchecked
Name: "associate_mm"; Description: ".mm 思维导图文件使用 freemind-rs 打开（仅加入“打开方式”；系统尚无默认程序时才设为默认，不会覆盖已有默认程序）"; GroupDescription: "文件关联（可选）:"; Flags: unchecked

[Files]
Source: "..\..\target\release\freemind-rs.exe"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\assets\demo.mm"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\README.md"; DestDir: "{app}"; Flags: ignoreversion
Source: "..\..\LICENSE"; DestDir: "{app}"; Flags: ignoreversion
; T57 随程序嵌入的 Noto Sans SC 字体为 SIL OFL 1.1，安装包同时携带其许可文本。
Source: "..\..\assets\fonts\OFL-NotoSansSC.txt"; DestDir: "{app}\licenses"; Flags: ignoreversion

[Icons]
Name: "{autoprograms}\freemind-rs"; Filename: "{app}\freemind-rs.exe"; IconFilename: "{app}\freemind-rs.exe"
Name: "{autodesktop}\freemind-rs"; Filename: "{app}\freemind-rs.exe"; Tasks: desktopicon; IconFilename: "{app}\freemind-rs.exe"

[Run]
Filename: "{app}\freemind-rs.exe"; Description: "运行 freemind-rs"; Flags: nowait postinstall skipifsilent

[Registry]
; 仅当用户勾选 associate_mm 时登记；全部位于 HKCU，卸载时由 Inno 依据安装日志回滚。
; ProgID：文件类型说明、默认图标与打开命令。
Root: HKCU; Subkey: "Software\Classes\FreemindRs.mm"; ValueType: string; ValueName: ""; ValueData: "FreeMind 思维导图"; Tasks: associate_mm; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\FreemindRs.mm\DefaultIcon"; ValueType: string; ValueName: ""; ValueData: "{app}\freemind-rs.exe,0"; Tasks: associate_mm; Flags: uninsdeletekey
Root: HKCU; Subkey: "Software\Classes\FreemindRs.mm\shell\open\command"; ValueType: string; ValueName: ""; ValueData: """{app}\freemind-rs.exe"" ""%1"""; Tasks: associate_mm; Flags: uninsdeletekey
; “打开方式”列表登记：不改变 .mm 的默认程序，只让资源管理器的“打开方式”出现 freemind-rs。
Root: HKCU; Subkey: "Software\Classes\.mm\OpenWithProgids"; ValueType: string; ValueName: "FreemindRs.mm"; ValueData: ""; Tasks: associate_mm; Flags: uninsdeletevalue

[Code]
// 是否由本安装器把 .mm 的 HKCU 默认值改成了 FreemindRs.mm。
// 仅在用户勾选关联、没有 UserChoice、且系统（HKCR 合并视图）尚无其他默认程序时才会写入。
function ShouldSetMmDefault(): Boolean;
var
  Existing: String;
begin
  Result := False;
  if RegKeyExists(HKEY_CURRENT_USER, 'Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.mm\UserChoice') then
  begin
    Log('检测到 .mm 已有 UserChoice，保留用户当前默认程序，不写默认关联');
    Exit;
  end;
  if RegQueryStringValue(HKEY_CLASSES_ROOT, '.mm', '', Existing) and (Existing <> '') and (Existing <> 'FreemindRs.mm') then
  begin
    Log('检测到已有 .mm 默认关联 "' + Existing + '"，保留不改，仅登记“打开方式”');
    Exit;
  end;
  Result := True;
end;

// 撤销本程序自己的 .mm 关联登记（ProgID、OpenWithProgids 值、仅当仍指向本程序的默认值）。
// 其它程序的登记与用户通过 Windows 设置选择的默认程序（UserChoice）一律不动。
procedure RemoveMmRegistration();
var
  Current: String;
begin
  if RegKeyExists(HKEY_CURRENT_USER, 'Software\Classes\FreemindRs.mm') then
  begin
    if RegDeleteKeyIncludingSubkeys(HKEY_CURRENT_USER, 'Software\Classes\FreemindRs.mm') then
      Log('已移除 ProgID HKCU\Software\Classes\FreemindRs.mm')
    else
      Log('移除 ProgID HKCU\Software\Classes\FreemindRs.mm 失败');
  end;
  if RegValueExists(HKEY_CURRENT_USER, 'Software\Classes\.mm\OpenWithProgids', 'FreemindRs.mm') then
  begin
    if RegDeleteValue(HKEY_CURRENT_USER, 'Software\Classes\.mm\OpenWithProgids', 'FreemindRs.mm') then
      Log('已移除 .mm OpenWithProgids 中的 FreemindRs.mm');
    RegDeleteKeyIfEmpty(HKEY_CURRENT_USER, 'Software\Classes\.mm\OpenWithProgids');
  end;
  // 只删除本程序写入的默认值：如果用户之后把 .mm 默认改成了别的程序，保持用户选择不动。
  if RegQueryStringValue(HKEY_CURRENT_USER, 'Software\Classes\.mm', '', Current) and (Current = 'FreemindRs.mm') then
  begin
    if RegDeleteValue(HKEY_CURRENT_USER, 'Software\Classes\.mm', '') then
      Log('已撤销本程序写入的 HKCU .mm 默认关联');
    RegDeleteKeyIfEmpty(HKEY_CURRENT_USER, 'Software\Classes\.mm');
  end;
end;

procedure CurStepChanged(CurStep: TSetupStep);
begin
  if CurStep = ssPostInstall then
  begin
    if WizardIsTaskSelected('associate_mm') then
    begin
      if ShouldSetMmDefault() then
      begin
        if RegWriteStringValue(HKEY_CURRENT_USER, 'Software\Classes\.mm', '', 'FreemindRs.mm') then
          Log('已写入 HKCU .mm 默认关联：FreemindRs.mm')
        else
          Log('写入 HKCU .mm 默认关联失败；仅保留“打开方式”登记');
      end;
    end
    else
    begin
      // Inno 6.7 对同一 AppId 的重装/升级采用原地更新并追加卸载日志，不会先跑旧卸载器；
      // 因此取消勾选关联时必须由本安装器主动撤销此前留下的本程序登记，否则会残存到最终卸载。
      Log('未勾选 .mm 关联任务：撤销本程序此前留下的关联登记（不触碰其它程序）');
      RemoveMmRegistration();
    end;
  end;
end;

procedure CurUninstallStepChanged(CurUninstallStep: TUninstallStep);
begin
  if CurUninstallStep = usUninstall then
  begin
    Log('卸载：移除本程序的 .mm 关联登记（不触碰其它程序与用户数据）');
    RemoveMmRegistration();
    // [Registry] 中带 uninsdeletekey/uninsdeletevalue 的条目由 Inno 卸载日志再回滚一次；
    // 上述主动清理保证即使升级时取消勾选过关联，卸载后也不会残留。
  end;
end;
