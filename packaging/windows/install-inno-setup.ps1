#Requires -Version 5.1
<#
.SYNOPSIS
  为本地打包或 CI 准备固定版本的 Inno Setup（按当前用户静默安装，无需管理员权限）。

.DESCRIPTION
  默认固定安装 Inno Setup 6.7.3，并从 GitHub Release 下载后校验 SHA-256；
  脚本文件包本身未提供中文语言文件，安装器界面使用 Inno 自带英文消息，任务说明为中文。
  已检测到 ISCC.exe 时直接复用，不重复下载或安装。
  若处于 GitHub Actions，会把 Inno 安装目录追加到 GITHUB_PATH。

.NOTES
  本脚本只影响当前用户（%LOCALAPPDATA%\Programs\Inno Setup 6）；
  不会修改系统级注册表或全局 PATH。
#>
[CmdletBinding()]
param(
    # 固定版本与哈希：与 release.yml 中构建 Windows 安装包所用版本一致，便于复现。
    [string]$Version = '6.7.3',
    [string]$Sha256 = '9C73C3BAE7ED48D44112A0F48E66742C00090BDB5BEF71D9D3C056C66E97B732',
    [string]$InstallDir = ''
)

$ErrorActionPreference = 'Stop'

function Find-Iscc {
    param([string[]]$ExtraPaths = @())
    $candidates = @()
    $cmd = Get-Command 'ISCC.exe' -ErrorAction SilentlyContinue
    if ($cmd) { $candidates += $cmd.Source }
    $candidates += $ExtraPaths
    $candidates += @(
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6\ISCC.exe'),
        (Join-Path $env:LOCALAPPDATA 'Programs\Inno\ISCC.exe'),
        (Join-Path ${env:ProgramFiles(x86)} 'Inno Setup 6\ISCC.exe'),
        (Join-Path $env:ProgramFiles 'Inno Setup 6\ISCC.exe')
    )
    foreach ($candidate in $candidates) {
        if ($candidate -and (Test-Path -LiteralPath $candidate)) { return (Resolve-Path -LiteralPath $candidate).Path }
    }
    return $null
}

$existing = Find-Iscc
if ($existing) {
    Write-Host "已找到 Inno Setup 编译器：$existing（跳过下载）"
    if ($env:GITHUB_PATH) {
        (Split-Path -Parent $existing) | Out-File -FilePath $env:GITHUB_PATH -Encoding utf8 -Append
    }
    exit 0
}

if (-not $InstallDir) {
    $InstallDir = Join-Path $env:LOCALAPPDATA 'Programs\Inno Setup 6'
}

# Inno Setup 官方 Release 标签把版本点号换成下划线，例如 6.7.3 -> is-6_7_3。
$tag = 'is-' + ($Version -replace '\.', '_')
$url = "https://github.com/jrsoftware/issrc/releases/download/$tag/innosetup-$Version.exe"
$downloaded = Join-Path $env:TEMP "innosetup-$Version-$(Get-Random).exe"

Write-Host "下载 Inno Setup $Version：$url"
Invoke-WebRequest -Uri $url -OutFile $downloaded -UseBasicParsing

$actual = (Get-FileHash -LiteralPath $downloaded -Algorithm SHA256).Hash.ToUpperInvariant()
if ($actual -ne $Sha256.ToUpperInvariant()) {
    Remove-Item -LiteralPath $downloaded -Force -ErrorAction SilentlyContinue
    throw "Inno Setup 安装器 SHA-256 不匹配：期望 $Sha256，实际 $actual"
}
Write-Host "SHA-256 校验通过：$actual"

# /CURRENTUSER：安装到当前用户目录；/VERYSILENT 等参数用于 CI 与本机自动化。
$argList = @(
    '/VERYSILENT',
    '/SUPPRESSMSGBOXES',
    '/NORESTART',
    '/CURRENTUSER',
    "/DIR=`"$InstallDir`""
)
$proc = Start-Process -FilePath $downloaded -ArgumentList $argList -Wait -PassThru
if ($proc.ExitCode -ne 0) {
    throw "Inno Setup 安装失败，退出码 $($proc.ExitCode)"
}

$iscc = Find-Iscc -ExtraPaths @((Join-Path $InstallDir 'ISCC.exe'))
if (-not $iscc) {
    throw "Inno Setup 安装完成但未找到 ISCC.exe（安装目录：$InstallDir）"
}
Write-Host "Inno Setup 已就绪：$iscc"
if ($env:GITHUB_PATH) {
    (Split-Path -Parent $iscc) | Out-File -FilePath $env:GITHUB_PATH -Encoding utf8 -Append
}
