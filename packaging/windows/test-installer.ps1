#Requires -Version 5.1
<#
.SYNOPSIS
  T81 Windows 安装包端到端验证：静默安装、可选 .mm 关联、升级保留数据、取消关联、卸载清理。

.DESCRIPTION
  只用当前用户范围的临时目录与 HKCU 注册表项，不改动 HKLM：
    1. 把用户偏好（模拟 %APPDATA%\freemind-rs\prefs.txt、session.json）与地图文档放到独立临时目录；
    2. 静默安装到含中文和空格的临时目录（勾选 associate_mm），检查程序文件、--help/--export 冒烟、
       ProgID/打开方式登记，以及“已有 .mm 默认程序不被覆盖”；
    3. 用一个高版本测试安装包（默认 99.0.0，仅测试用，不修改 Cargo.toml）升级，
       检查版本、程序与用户数据保留；
    4. 再次运行安装器并取消关联任务，检查关联登记可回退且用户数据保留；
    5. 重新勾选关联后卸载，检查程序文件/快捷方式/卸载项/关联登记全部移除，
       而用户偏好与地图文档哈希不变。

  测试结束后会尽量卸载并清理自己创建的注册表项与开始菜单快捷方式；
  开始菜单若原本已存在同名快捷方式会先备份再恢复。不会读写真实的 %APPDATA%\freemind-rs。

.PARAMETER Installer
  待验证的 Windows 安装包（freemind-rs-<版本>-windows-x86_64-setup.exe）。

.PARAMETER UpgradeInstaller
  可选：高版本测试安装包；省略时调用 build-installer.ps1 以 TestVersionOverride=99.0.0 现场构建。

.PARAMETER WorkRoot
  临时目录根；默认系统 %TEMP%。在受限沙箱中可指向仓库外可写目录。

.PARAMETER SkipAssociation
  跳过 .mm 关联相关断言（只验证安装/升级/卸载与数据保留）。

.PARAMETER Keep
  保留临时目录（含安装/卸载日志与导出结果）便于取证。

.NOTES
  安装包与程序未签名；脚本不会伪造签名或跳过失败断言。
#>
[CmdletBinding()]
param(
    [Parameter(Mandatory = $true)]
    [string]$Installer,
    [string]$UpgradeInstaller = '',
    [string]$WorkRoot = $env:TEMP,
    [switch]$SkipAssociation,
    [switch]$Keep
)

$ErrorActionPreference = 'Stop'

$script:Checks = New-Object System.Collections.Generic.List[string]

function Step {
    param([string]$Message)
    Write-Host "==> $Message"
    $script:Checks.Add($Message)
}

function Assert-True {
    param([bool]$Condition, [string]$Message)
    if (-not $Condition) { throw "断言失败：$Message" }
}

function Assert-Equal {
    param($Actual, $Expected, [string]$Message)
    if ("$Actual" -ne "$Expected") {
        throw "断言失败：$Message（期望 '$Expected'，实际 '$Actual'）"
    }
}

function Get-RegistryRoot {
    param([ValidateSet('HKCU', 'HKLM', 'HKCR')][string]$Hive)
    switch ($Hive) {
        'HKCU' { return [Microsoft.Win32.Registry]::CurrentUser }
        'HKLM' { return [Microsoft.Win32.Registry]::LocalMachine }
        'HKCR' { return [Microsoft.Win32.Registry]::ClassesRoot }
    }
}

# 读取注册表值；键或值不存在时返回 $null。默认值用空字符串名称读取。
function Get-RegValue {
    param([ValidateSet('HKCU', 'HKLM', 'HKCR')][string]$Hive, [string]$SubKey, [string]$Name = '')
    $root = Get-RegistryRoot $Hive
    $key = $root.OpenSubKey($SubKey, $false)
    if ($null -eq $key) { return $null }
    try {
        $names = $key.GetValueNames()
        if ($names -notcontains $Name) { return $null }
        return $key.GetValue($Name, $null, [Microsoft.Win32.RegistryValueOptions]::DoNotExpandEnvironmentNames)
    } finally {
        $key.Close()
    }
}

function Test-RegKey {
    param([ValidateSet('HKCU', 'HKLM', 'HKCR')][string]$Hive, [string]$SubKey)
    $root = Get-RegistryRoot $Hive
    $key = $root.OpenSubKey($SubKey, $false)
    if ($null -eq $key) { return $false }
    $key.Close()
    return $true
}

function Test-RegValue {
    param([ValidateSet('HKCU', 'HKLM', 'HKCR')][string]$Hive, [string]$SubKey, [string]$Name = '')
    $root = Get-RegistryRoot $Hive
    $key = $root.OpenSubKey($SubKey, $false)
    if ($null -eq $key) { return $false }
    try {
        return ($key.GetValueNames() -contains $Name)
    } finally {
        $key.Close()
    }
}

# 列出 OpenWithProgids 等键下的值名（REG_NONE 空值也能被 GetValueNames 发现）。
function Get-RegValueNames {
    param([ValidateSet('HKCU', 'HKLM', 'HKCR')][string]$Hive, [string]$SubKey)
    $root = Get-RegistryRoot $Hive
    $key = $root.OpenSubKey($SubKey, $false)
    if ($null -eq $key) { return @() }
    try {
        return @($key.GetValueNames())
    } finally {
        $key.Close()
    }
}

# 查找当前用户的 freemind-rs 卸载项，返回卸载项完整注册表路径列表。
function Get-FreemindUninstallKeys {
    $basePath = 'Software\Microsoft\Windows\CurrentVersion\Uninstall'
    $root = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey($basePath, $false)
    if ($null -eq $root) { return @() }
    $result = @()
    try {
        foreach ($name in $root.GetSubKeyNames()) {
            $sub = $root.OpenSubKey($name, $false)
            if ($null -eq $sub) { continue }
            try {
                $display = [string]$sub.GetValue('DisplayName', '')
                if ($display -like 'freemind-rs*') {
                    $result += (Join-Path $basePath $name)
                }
            } finally {
                $sub.Close()
            }
        }
    } finally {
        $root.Close()
    }
    return @($result)
}

# 只清理本测试安装器创建过的 HKCU 关联登记（用于失败时的兜底，正常路径由卸载器完成）。
function Remove-OurAssociationLeftovers {
    $progIdPath = 'Software\Classes\FreemindRs.mm'
    try {
        $classes = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Classes', $true)
        if ($null -ne $classes) {
            try {
                if ($classes.OpenSubKey('FreemindRs.mm', $false)) {
                    $classes.DeleteSubKeyTree('FreemindRs.mm', $false)
                    Write-Host "兜底清理：删除 HKCU\Software\Classes\FreemindRs.mm"
                }
                $mm = $classes.OpenSubKey('.mm', $true)
                if ($null -ne $mm) {
                    try {
                        $openWith = $mm.OpenSubKey('OpenWithProgids', $true)
                        if ($null -ne $openWith) {
                            try {
                                if ($openWith.GetValueNames() -contains 'FreemindRs.mm') {
                                    $openWith.DeleteValue('FreemindRs.mm', $false)
                                    Write-Host '兜底清理：删除 .mm OpenWithProgids 中的 FreemindRs.mm'
                                }
                            } finally { $openWith.Close() }
                        }
                        if ([string]$mm.GetValue('', '') -eq 'FreemindRs.mm') {
                            $mm.DeleteValue('', $false)
                            Write-Host '兜底清理：删除 HKCU .mm 默认值 FreemindRs.mm'
                        }
                    } finally { $mm.Close() }
                    # 若 .mm 键已空（仅本测试创建），一并移除。
                    if (($classes.GetSubKeyNames() -contains '.mm')) {
                        $mmCheck = $classes.OpenSubKey('.mm', $false)
                        if ($null -ne $mmCheck) {
                            $empty = ($mmCheck.SubKeyCount -eq 0) -and ($mmCheck.ValueCount -eq 0)
                            $mmCheck.Close()
                            if ($empty) { $classes.DeleteSubKey('.mm', $false) }
                        }
                    }
                }
            } finally { $classes.Close() }
        }
        $uninstallBase = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey('Software\Microsoft\Windows\CurrentVersion\Uninstall', $true)
        if ($null -ne $uninstallBase) {
            try {
                foreach ($keyPath in (Get-FreemindUninstallKeys)) {
                    $name = Split-Path -Leaf $keyPath
                    $uninstallBase.DeleteSubKeyTree($name, $false)
                    Write-Host "兜底清理：删除卸载项 $keyPath"
                }
            } finally { $uninstallBase.Close() }
        }
    } catch {
        Write-Warning "兜底清理关联登记时出错：$($_.Exception.Message)"
    }
}

$repoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
$installerPath = (Resolve-Path -LiteralPath $Installer).Path
if (-not (Test-Path -LiteralPath $installerPath)) { throw "安装包不存在：$Installer" }
$setupName = Split-Path -Leaf $installerPath
if ($setupName -notmatch '^freemind-rs-(.+)-windows-x86_64-setup\.exe$') {
    throw "安装包文件名不符合 freemind-rs-<版本>-windows-x86_64-setup.exe：$setupName"
}
$expectedVersion = $Matches[1]

if (-not (Test-Path -LiteralPath $WorkRoot)) {
    New-Item -ItemType Directory -Force -Path $WorkRoot | Out-Null
}
$workRootAbs = (Resolve-Path -LiteralPath $WorkRoot).Path
$runRoot = Join-Path $workRootAbs ("fm-installer-test-" + (Get-Date -Format 'yyyyMMdd-HHmmss') + '-' + (Get-Random -Maximum 100000))
$pkgDir = Join-Path $runRoot '安装包 目录'
$installDir = Join-Path $runRoot '安装 目录\freemind-rs'
$fakeAppData = Join-Path $runRoot '模拟 用户配置\AppData\Roaming'
$fakeDocs = Join-Path $runRoot '模拟 文档\我的导图'
$outputDir = Join-Path $runRoot '验证 输出'
$logDir = Join-Path $runRoot '日志'

# 开始菜单快捷方式可能在测试前已存在（用户自己创建），先备份，测试结束恢复。
$startMenuShortcut = Join-Path ([Environment]::GetFolderPath('Programs')) 'freemind-rs.lnk'
$shortcutBackup = Join-Path $runRoot 'backup-freemind-rs.lnk'
$shortcutExistedBefore = Test-Path -LiteralPath $startMenuShortcut
$installed = $false
$succeeded = $false

try {
    # 注意：不预先创建 $installDir，让安装器自己创建安装目录，
    # 这样卸载器才能按其记录删除该目录（预先创建会被视为用户目录而保留）。
    foreach ($dir in @($pkgDir, (Join-Path $fakeAppData 'freemind-rs'), $fakeDocs, $outputDir, $logDir)) {
        New-Item -ItemType Directory -Force -Path $dir | Out-Null
    }
    if ($shortcutExistedBefore) {
        Copy-Item -LiteralPath $startMenuShortcut -Destination $shortcutBackup -Force
        Write-Host "注意：开始菜单已存在 freemind-rs 快捷方式，已备份到 $shortcutBackup"
    }

    # 复制安装包到中文路径下运行，验证安装器自身能处理中文路径。
    $setupInChinesePath = Join-Path $pkgDir $setupName
    Copy-Item -LiteralPath $installerPath -Destination $setupInChinesePath -Force

    # 模拟用户偏好（与 src/app.rs 中 config_dir 一致：%APPDATA%\freemind-rs）与地图文档。
    $prefsPath = Join-Path (Join-Path $fakeAppData 'freemind-rs') 'prefs.txt'
    $sessionPath = Join-Path (Join-Path $fakeAppData 'freemind-rs') 'session.json'
    $mapPath = Join-Path $fakeDocs '我的思维导图.mm'
    Copy-Item -LiteralPath (Join-Path $repoRoot 'assets\demo.mm') -Destination $mapPath -Force
    $prefsContent = @(
        '# freemind-rs 测试偏好：升级/卸载后应保持不变（T81）',
        'theme=dark',
        'language=zh',
        'ui_font_size=16',
        'node_font_size=15',
        "recent_files=$mapPath"
    ) -join "`n"
    Set-Content -LiteralPath $prefsPath -Value $prefsContent -Encoding UTF8
    Set-Content -LiteralPath $sessionPath -Value '{"open":"我的思维导图.mm"}' -Encoding UTF8

    # 记录用户数据哈希，后续每个阶段都对比，确保安装/升级/卸载从未改写或删除用户数据。
    $prefsHash = (Get-FileHash -LiteralPath $prefsPath -Algorithm SHA256).Hash
    $sessionHash = (Get-FileHash -LiteralPath $sessionPath -Algorithm SHA256).Hash
    $mapHash = (Get-FileHash -LiteralPath $mapPath -Algorithm SHA256).Hash

    function Assert-UserData {
        param([string]$Phase)
        Assert-True (Test-Path -LiteralPath $prefsPath) "用户偏好 prefs.txt 仍存在（$Phase）"
        Assert-True (Test-Path -LiteralPath $sessionPath) "用户会话 session.json 仍存在（$Phase）"
        Assert-True (Test-Path -LiteralPath $mapPath) "用户地图文档仍存在（$Phase）"
        Assert-Equal (Get-FileHash -LiteralPath $prefsPath -Algorithm SHA256).Hash $prefsHash "prefs.txt 内容未被改写（$Phase）"
        Assert-Equal (Get-FileHash -LiteralPath $sessionPath -Algorithm SHA256).Hash $sessionHash "session.json 内容未被改写（$Phase）"
        Assert-Equal (Get-FileHash -LiteralPath $mapPath -Algorithm SHA256).Hash $mapHash "地图文档内容未被改写（$Phase）"
    }

    function Invoke-Setup {
        param([string]$SetupPath, [string]$TargetDir, [string]$LogName, [string]$Tasks = '__OMIT__')
        $logPath = Join-Path $logDir $LogName
        $arguments = @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/DIR=`"$TargetDir`"", "/LOG=`"$logPath`"")
        # Tasks 为空字符串表示取消全部任务（用于升级时取消 .mm 关联）；'__OMIT__' 表示不传 /TASKS。
        if ($Tasks -ne '__OMIT__') { $arguments += "/TASKS=`"$Tasks`"" }
        $proc = Start-Process -FilePath $SetupPath -ArgumentList $arguments -Wait -PassThru
        if ($proc.ExitCode -ne 0) {
            throw "安装器 $SetupPath 退出码 $($proc.ExitCode)，日志：$logPath"
        }
        if (-not (Test-Path -LiteralPath $logPath)) { throw "安装器未生成日志：$logPath" }
    }

    function Assert-InstalledProgram {
        param([string]$Phase)
        foreach ($name in @('freemind-rs.exe', 'demo.mm', 'README.md', 'LICENSE', 'licenses\OFL-NotoSansSC.txt', 'unins000.exe')) {
            Assert-True (Test-Path -LiteralPath (Join-Path $installDir $name)) "安装目录包含 $name（$Phase）"
        }
        $keys = @(Get-FreemindUninstallKeys)
        Assert-Equal $keys.Count 1 "当前用户卸载项恰好一个（$Phase）"
        $displayVersion = Get-RegValue HKCU $keys[0] 'DisplayVersion'
        Assert-Equal $displayVersion $expectedVersion "卸载项 DisplayVersion 为安装包版本（$Phase）"
        $displayName = Get-RegValue HKCU $keys[0] 'DisplayName'
        Assert-True ([string]$displayName -like 'freemind-rs*') "卸载项 DisplayName 指向 freemind-rs（$Phase）"
    }

    function Assert-RunSmoke {
        param([string]$Phase)
        $exe = Join-Path $installDir 'freemind-rs.exe'
        $oldAppData = $env:APPDATA
        $env:APPDATA = $fakeAppData
        try {
            $helpText = (& $exe --help 2>&1 | Out-String)
            Assert-True ($LASTEXITCODE -eq 0) "exe --help 退出码为 0（$Phase）"
            Assert-True ($helpText -match 'freemind-rs' -and $helpText -match '--export') "exe --help 输出包含用法（$Phase）"
            $exportPath = Join-Path $outputDir ("已安装 导出-$Phase.html")
            $exportText = (& $exe --export html (Join-Path $installDir 'demo.mm') $exportPath 2>&1 | Out-String)
            Assert-True ($LASTEXITCODE -eq 0) "exe --export html 退出码为 0（$Phase）：$exportText"
            Assert-True (Test-Path -LiteralPath $exportPath) "导出文件已生成（$Phase）"
            Assert-True ((Get-Item -LiteralPath $exportPath).Length -gt 500) "导出文件非空（$Phase）"
        } finally {
            $env:APPDATA = $oldAppData
        }
    }

    if (-not $SkipAssociation) {
        $progIdKey = 'Software\Classes\FreemindRs.mm'
        $openWithKey = 'Software\Classes\.mm\OpenWithProgids'
        $userChoiceKey = 'Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.mm\UserChoice'
        $hkcrDefaultBefore = Get-RegValue HKCR '.mm' ''
        $hkcuDefaultBefore = Get-RegValue HKCU 'Software\Classes\.mm' ''
        $hklmDefaultBefore = Get-RegValue HKLM 'Software\Classes\.mm' ''
        $hklmKeyBefore = Test-RegKey HKLM 'Software\Classes\.mm'
        $userChoiceKeyBefore = Test-RegKey HKCU $userChoiceKey
        $userChoiceBefore = Get-RegValue HKCU $userChoiceKey 'ProgId'
        $otherOpenWithBefore = @((Get-RegValueNames HKCU $openWithKey) | Where-Object { $_ -ne 'FreemindRs.mm' } | Sort-Object)

        # 防止上次失败残留误导测试，也避免覆盖用户已有的同名关联。
        if (Test-RegKey HKCU $progIdKey) { throw "检测到已存在的 HKCU\$progIdKey；可能是上次测试残留，请确认后手工清理再运行" }
        if (Test-RegValue HKCU $openWithKey 'FreemindRs.mm') { throw "检测到已存在的 .mm OpenWithProgids\FreemindRs.mm 登记，请确认后清理" }
        if ("$hkcrDefaultBefore" -eq 'FreemindRs.mm') { throw "系统当前 .mm 默认已指向 FreemindRs.mm，请确认后清理" }

        # 与 freemind-rs.iss 中 ShouldSetMmDefault 的判定保持一致：
        # 只有没有 UserChoice 且系统没有其他 .mm 默认程序时，安装器才会写默认值。
        $canSetDefault = (-not $userChoiceKeyBefore) -and ([string]::IsNullOrEmpty("$hkcrDefaultBefore") -or "$hkcrDefaultBefore" -eq 'FreemindRs.mm')
        $expectedDefaultAfterAssoc = if ($canSetDefault) { 'FreemindRs.mm' } else { $hkcrDefaultBefore }
        $expectedHkcuDefaultAfterAssoc = if ($canSetDefault) { 'FreemindRs.mm' } else { $hkcuDefaultBefore }
        Write-Host ("安装前 .mm 状态：HKCR 默认='{0}'；HKCU 默认='{1}'；UserChoice 键={2}；将写入默认关联={3}" -f $hkcrDefaultBefore, $hkcuDefaultBefore, $userChoiceKeyBefore, $canSetDefault)

        function Assert-AssociationInstalled {
            param([string]$Phase)
            Assert-True (Test-RegKey HKCU $progIdKey) "ProgID HKCU\Software\Classes\FreemindRs.mm 已登记（$Phase）"
            $command = [string](Get-RegValue HKCU "$progIdKey\shell\open\command" '')
            $expectedCommand = '"' + (Join-Path $installDir 'freemind-rs.exe') + '" "%1"'
            Assert-Equal $command $expectedCommand "ProgID 打开命令指向当前安装目录（$Phase）"
            Assert-True (Test-RegValue HKCU $openWithKey 'FreemindRs.mm') "OpenWithProgids 含 FreemindRs.mm（$Phase）"
            Assert-Equal (Get-RegValue HKCR '.mm' '') $expectedDefaultAfterAssoc ".mm 默认关联符合“不覆盖已有程序”的预期（$Phase）"
            Assert-Equal (Get-RegValue HKCU 'Software\Classes\.mm' '') $expectedHkcuDefaultAfterAssoc ".mm HKCU 默认值符合预期（$Phase）"
            Assert-Equal (Test-RegKey HKCU $userChoiceKey) $userChoiceKeyBefore "UserChoice 键状态未被改动（$Phase）"
            Assert-Equal (Get-RegValue HKCU $userChoiceKey 'ProgId') $userChoiceBefore "UserChoice ProgId 未被改动（$Phase）"
            Assert-Equal (Test-RegKey HKLM 'Software\Classes\.mm') $hklmKeyBefore "HKLM .mm 键状态未被改动（$Phase）"
            Assert-Equal (Get-RegValue HKLM 'Software\Classes\.mm' '') $hklmDefaultBefore "HKLM .mm 默认值未被改动（$Phase）"
        }

        function Assert-AssociationRemoved {
            param([string]$Phase)
            Assert-True (-not (Test-RegKey HKCU $progIdKey)) "ProgID 已移除（$Phase）"
            Assert-True (-not (Test-RegValue HKCU $openWithKey 'FreemindRs.mm')) "OpenWithProgids 不再含 FreemindRs.mm（$Phase）"
            Assert-Equal (Get-RegValue HKCR '.mm' '') $hkcrDefaultBefore ".mm 默认关联恢复为测试前状态（$Phase）"
            Assert-Equal (Get-RegValue HKCU 'Software\Classes\.mm' '') $hkcuDefaultBefore ".mm HKCU 默认值恢复为测试前状态（$Phase）"
            $otherOpenWithAfter = @((Get-RegValueNames HKCU $openWithKey) | Where-Object { $_ -ne 'FreemindRs.mm' } | Sort-Object)
            Assert-Equal ($otherOpenWithAfter -join '|') ($otherOpenWithBefore -join '|') "OpenWithProgids 中原有其他值保持不变（$Phase）"
            Assert-Equal (Test-RegKey HKCU $userChoiceKey) $userChoiceKeyBefore "UserChoice 键状态未被改动（$Phase）"
            Assert-Equal (Get-RegValue HKCU $userChoiceKey 'ProgId') $userChoiceBefore "UserChoice ProgId 未被改动（$Phase）"
            Assert-Equal (Test-RegKey HKLM 'Software\Classes\.mm') $hklmKeyBefore "HKLM .mm 键状态未被改动（$Phase）"
            Assert-Equal (Get-RegValue HKLM 'Software\Classes\.mm' '') $hklmDefaultBefore "HKLM .mm 默认值未被改动（$Phase）"
        }
    }

    # ---------- 阶段 1：静默安装（勾选 .mm 关联） ----------
    Step "阶段 1：静默安装 $expectedVersion 到中文路径（勾选 associate_mm）"
    Invoke-Setup -SetupPath $setupInChinesePath -TargetDir $installDir -LogName '01-install.log' -Tasks 'associate_mm'
    $installed = $true
    Assert-InstalledProgram '安装后'
    Assert-RunSmoke '安装后'
    Assert-UserData '安装后'
    if (-not $SkipAssociation) { Assert-AssociationInstalled '安装后' }
    Assert-True (Test-Path -LiteralPath $startMenuShortcut) '开始菜单快捷方式已创建（安装后）'

    # ---------- 阶段 2：高版本测试安装包升级（保留关联） ----------
    $upgradeVersion = '99.0.0'
    $upgradeSetup = ''
    if ($UpgradeInstaller) {
        $upgradeSource = (Resolve-Path -LiteralPath $UpgradeInstaller).Path
        $upgradeDir = Join-Path $runRoot '升级安装器'
        New-Item -ItemType Directory -Force -Path $upgradeDir | Out-Null
        $upgradeSetup = Join-Path $upgradeDir (Split-Path -Leaf $upgradeSource)
        Copy-Item -LiteralPath $upgradeSource -Destination $upgradeSetup -Force
        if ((Split-Path -Leaf $upgradeSource) -notmatch '^freemind-rs-(.+)-windows-x86_64-setup\.exe$') {
            throw "升级安装包文件名不符合约定：$(Split-Path -Leaf $upgradeSource)"
        }
        $upgradeVersion = $Matches[1]
    } else {
        Step "阶段 2：用 build-installer.ps1 构建测试用高版本 $upgradeVersion 安装包（不改 Cargo.toml）"
        $upgradeDir = Join-Path $runRoot '升级安装器'
        & (Join-Path $PSScriptRoot 'build-installer.ps1') -RepoRoot $repoRoot -OutputDir $upgradeDir -TestVersionOverride $upgradeVersion
        $upgradeSetup = Join-Path $upgradeDir "freemind-rs-$upgradeVersion-windows-x86_64-setup.exe"
        if (-not (Test-Path -LiteralPath $upgradeSetup)) { throw "未生成升级测试安装包：$upgradeSetup" }
    }
    Step "阶段 2：升级到测试版本 $upgradeVersion 到同一目录（保留 associate_mm）"
    $expectedVersion = $upgradeVersion
    $setupInChinesePath = Join-Path $pkgDir (Split-Path -Leaf $upgradeSetup)
    Copy-Item -LiteralPath $upgradeSetup -Destination $setupInChinesePath -Force
    Invoke-Setup -SetupPath $setupInChinesePath -TargetDir $installDir -LogName '02-upgrade.log' -Tasks 'associate_mm'
    Assert-InstalledProgram '升级后'
    Assert-RunSmoke '升级后'
    Assert-UserData '升级后'
    if (-not $SkipAssociation) { Assert-AssociationInstalled '升级后' }

    # ---------- 阶段 3：升级/重装时取消 .mm 关联，验证关联可回退 ----------
    if (-not $SkipAssociation) {
        Step '阶段 3：再次运行安装器并取消关联任务（/TASKS=""），验证关联登记可回退且用户数据保留'
        Invoke-Setup -SetupPath $setupInChinesePath -TargetDir $installDir -LogName '03-reinstall-no-assoc.log' -Tasks ''
        Assert-InstalledProgram '取消关联后'
        Assert-UserData '取消关联后'
        Assert-AssociationRemoved '取消关联后'
        Assert-True (Test-Path -LiteralPath $startMenuShortcut) '开始菜单快捷方式仍存在（取消关联后）'
    }

    # ---------- 阶段 4：重新勾选关联（卸载前有登记） ----------
    if (-not $SkipAssociation) {
        Step '阶段 4：重新勾选 associate_mm 安装，确保卸载前存在关联登记'
        Invoke-Setup -SetupPath $setupInChinesePath -TargetDir $installDir -LogName '04-reinstall-assoc.log' -Tasks 'associate_mm'
        Assert-InstalledProgram '恢复关联后'
        Assert-UserData '恢复关联后'
        Assert-AssociationInstalled '恢复关联后'
    }

    # ---------- 阶段 5：卸载（只删程序文件，保留用户数据与关联回退） ----------
    Step '阶段 5：静默卸载，验证程序文件/快捷方式/卸载项/关联登记清理，用户数据保留'
    $uninstaller = Join-Path $installDir 'unins000.exe'
    Assert-True (Test-Path -LiteralPath $uninstaller) '卸载器 unins000.exe 存在'
    $uninstallLog = Join-Path $logDir '05-uninstall.log'
    $uninstallProc = Start-Process -FilePath $uninstaller -ArgumentList @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART', "/LOG=`"$uninstallLog`"") -Wait -PassThru
    if ($uninstallProc.ExitCode -ne 0) { throw "卸载器退出码 $($uninstallProc.ExitCode)，日志：$uninstallLog" }
    $deadline = (Get-Date).AddSeconds(120)
    while ((Get-Date) -lt $deadline) {
        $exeGone = -not (Test-Path -LiteralPath (Join-Path $installDir 'freemind-rs.exe'))
        $keyGone = (@(Get-FreemindUninstallKeys).Count -eq 0)
        if ($exeGone -and $keyGone) { break }
        Start-Sleep -Milliseconds 500
    }
    Assert-True (-not (Test-Path -LiteralPath (Join-Path $installDir 'freemind-rs.exe'))) '卸载后 freemind-rs.exe 已移除'
    Assert-True (-not (Test-Path -LiteralPath (Join-Path $installDir 'demo.mm'))) '卸载后安装目录中的 demo.mm 已移除'
    Assert-True (-not (Test-Path -LiteralPath $installDir)) '卸载后安装目录已移除（未被用户数据占用）'
    Assert-Equal (@(Get-FreemindUninstallKeys).Count) 0 '当前用户卸载项已移除'
    Assert-True (-not (Test-Path -LiteralPath $startMenuShortcut)) '开始菜单快捷方式已移除'
    Assert-UserData '卸载后'
    if (-not $SkipAssociation) { Assert-AssociationRemoved '卸载后' }
    $installed = $false
    $succeeded = $true
    Write-Host ''
    Write-Host "通过：$($script:Checks.Count) 个步骤全部成功。"
} catch {
    Write-Host ''
    Write-Host "失败：$($_.Exception.Message)" -ForegroundColor Red
    throw
} finally {
    # 尽力恢复环境：未卸载则静默卸载；关联登记有残留则只清理本测试创建的部分。
    if ($installed -and (Test-Path -LiteralPath (Join-Path $installDir 'unins000.exe'))) {
        try {
            Start-Process -FilePath (Join-Path $installDir 'unins000.exe') -ArgumentList @('/VERYSILENT', '/SUPPRESSMSGBOXES', '/NORESTART') -Wait | Out-Null
            Start-Sleep -Seconds 2
        } catch {
            Write-Warning "失败兜底卸载时出错：$($_.Exception.Message)"
        }
    }
    if (-not $SkipAssociation) {
        Remove-OurAssociationLeftovers
    }
    # 恢复开始菜单快捷方式：原本有则恢复备份；原本没有但残留则删除。
    try {
        if ($shortcutExistedBefore) {
            if (Test-Path -LiteralPath $shortcutBackup) {
                Copy-Item -LiteralPath $shortcutBackup -Destination $startMenuShortcut -Force
            }
        } elseif (Test-Path -LiteralPath $startMenuShortcut) {
            Remove-Item -LiteralPath $startMenuShortcut -Force
        }
    } catch {
        Write-Warning "恢复开始菜单快捷方式时出错：$($_.Exception.Message)"
    }
    if ($Keep -or -not $succeeded) {
        Write-Host "保留测试目录：$runRoot"
    } else {
        try { Remove-Item -LiteralPath $runRoot -Recurse -Force -ErrorAction Stop } catch { Write-Warning "清理测试目录失败：$($_.Exception.Message)" }
    }
}
