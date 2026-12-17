#Requires -Version 5.1
<#
.SYNOPSIS
  用 Inno Setup 构建 freemind-rs 的 Windows 按用户安装包（T81）。

.DESCRIPTION
  版本号默认从仓库根目录 Cargo.toml 的 [package] version 读取，输出文件放在仓库根目录，
  文件名稳定为 freemind-rs-<版本>-windows-x86_64-setup.exe（与便携 zip 并列，便于发布上传）。
  构建前要求已存在 target\release\freemind-rs.exe（先运行 cargo build --release --locked）。
  正式构建与 release.yml 不传 -TestVersionOverride，始终使用 Cargo.toml 版本；
  该参数只供 test-installer.ps1 构造高版本测试安装包，验证升级保留用户数据。

.NOTES
  安装包未签名（Inno Setup 写入的 VersionInfo 仅含版本信息，不做 Authenticode 签名）。
#>
[CmdletBinding()]
param(
    # 仓库根目录；默认取本脚本所在目录的上两级。
    [string]$RepoRoot = '',
    # Inno Setup 编译器路径；留空时自动探测 PATH、%LOCALAPPDATA%\Programs 与 Program Files。
    [string]$IsccPath = '',
    # 输出目录；默认仓库根目录（与便携 zip 产物一致）。
    [string]$OutputDir = '',
    # 仅用于本地/CI 升级路径测试的版本覆盖；正常构建保持为空并从 Cargo.toml 读取。
    [string]$TestVersionOverride = ''
)

$ErrorActionPreference = 'Stop'

if (-not $RepoRoot) {
    $RepoRoot = (Resolve-Path (Join-Path $PSScriptRoot '..\..')).Path
}
$RepoRoot = (Resolve-Path -LiteralPath $RepoRoot).Path

# 从 Cargo.toml 的 [package] 段读取版本号，避免硬编码导致安装包版本与程序不一致。
function Read-CargoVersion {
    param([string]$CargoTomlPath)
    if (-not (Test-Path -LiteralPath $CargoTomlPath)) {
        throw "未找到 Cargo.toml：$CargoTomlPath"
    }
    $lines = Get-Content -LiteralPath $CargoTomlPath -Encoding UTF8
    $inPackage = $false
    foreach ($line in $lines) {
        $trimmed = $line.Trim()
        if ($trimmed -match '^\[(.+)\]$') {
            $inPackage = ($Matches[1] -eq 'package')
            continue
        }
        if ($inPackage -and $trimmed -match '^version\s*=\s*"([^"]+)"') {
            return $Matches[1]
        }
    }
    throw "Cargo.toml 的 [package] 段中未找到 version 字段"
}

$version = if ($TestVersionOverride) { $TestVersionOverride } else { Read-CargoVersion (Join-Path $RepoRoot 'Cargo.toml') }
if ($version -notmatch '^\d+\.\d+\.\d+([\-+][0-9A-Za-z.\-+]+)?$') {
    throw "版本号格式无法识别：$version（期望语义化版本，如 0.4.0）"
}

# VersionInfoVersion 需要 4 段数字；取主版本去预发布后缀后补零。
$numericParts = @()
$base = ($version -split '[\-+]')[0]
foreach ($piece in $base.Split('.')) {
    $digits = ($piece -replace '[^0-9]', '')
    if ($digits) { $numericParts += [int]$digits } else { $numericParts += 0 }
}
while ($numericParts.Count -lt 4) { $numericParts += 0 }
$numericVersion = ($numericParts[0..3] -join '.')

$exePath = Join-Path $RepoRoot 'target\release\freemind-rs.exe'
foreach ($required in @($exePath, (Join-Path $RepoRoot 'assets\demo.mm'), (Join-Path $RepoRoot 'assets\app-icon.ico'), (Join-Path $RepoRoot 'README.md'), (Join-Path $RepoRoot 'LICENSE'), (Join-Path $PSScriptRoot 'freemind-rs.iss'))) {
    if (-not (Test-Path -LiteralPath $required)) {
        throw "缺少安装包输入：$required（可先运行 cargo build --release --locked）"
    }
}

if (-not $OutputDir) {
    $OutputDir = $RepoRoot
}
New-Item -ItemType Directory -Force -Path $OutputDir | Out-Null
$OutputDir = (Resolve-Path -LiteralPath $OutputDir).Path

# 探测 ISCC.exe：显式参数、PATH、按用户安装目录、Program Files。
function Resolve-Iscc {
    param([string]$Explicit)
    if ($Explicit) {
        if (-not (Test-Path -LiteralPath $Explicit)) { throw "指定的 ISCC.exe 不存在：$Explicit" }
        return (Resolve-Path -LiteralPath $Explicit).Path
    }
    $cmd = Get-Command 'ISCC.exe' -ErrorAction SilentlyContinue
    if ($cmd) { return $cmd.Source }
    $candidates = @(
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno\ISCC.exe'),
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe')
    )
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate)) { return (Resolve-Path -LiteralPath $candidate).Path }
    }
    throw '未找到 Inno Setup 编译器 ISCC.exe；请先运行 packaging\windows\install-inno-setup.ps1 或安装 Inno Setup 6.3+'
}

$iscc = Resolve-Iscc $IsccPath
$issPath = Join-Path $PSScriptRoot 'freemind-rs.iss'

Write-Host "构建 Windows 安装包：版本 $version（VersionInfo $numericVersion）"
Write-Host "  ISCC：$iscc"
Write-Host "  输出目录：$OutputDir"

# 传入的值为绝对路径；即使含空格，PowerShell 也会保持为单个参数。
$isccArgs = @(
    "/DAppVersion=$version",
    "/DAppVersionNumeric=$numericVersion",
    "/DOutputDir=$OutputDir",
    '/Qp',
    $issPath
)
& $iscc @isccArgs
if ($LASTEXITCODE -ne 0) {
    throw "Inno Setup 编译失败，退出码 $LASTEXITCODE"
}

$expected = Join-Path $OutputDir "freemind-rs-$version-windows-x86_64-setup.exe"
if (-not (Test-Path -LiteralPath $expected)) {
    throw "编译完成但未找到预期产物：$expected"
}
$file = Get-Item -LiteralPath $expected
Write-Host "安装包已生成：$($file.FullName)（$($file.Length) 字节）"
