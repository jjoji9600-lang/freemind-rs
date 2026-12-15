# T68 性能基线驱动（Windows PowerShell 7）。
#
# 前置：先构建带 perf feature 的 release 二进制：
#   cargo build --release --locked --features perf
#
# 用法示例：
#   pwsh -File freemind-rs-plan\perf-baseline.ps1
#   pwsh -File freemind-rs-plan\perf-baseline.ps1 -Mode headless -Sizes 1000,10000
#
# 每个场景单独起进程，避免深树栈溢出或内存失败点带走整轮结果；
# 结果日志与 summary.csv 写入 target/perf。APPDATA 指向隔离目录，使 GUI 基准使用默认偏好。
param(
    [string]$Exe = '',
    [string]$OutDir = '',
    [string[]]$Sizes = @('1000', '10000', '50000', '100000'),
    [ValidateSet('both', 'headless', 'gui')]
    [string]$Mode = 'both',
    [int]$HeadlessTimeoutSec = 300,
    [int]$GuiTimeoutSec = 180,
    [int]$GuiFrames = 3,
    [int]$GuiWarmup = 2,
    [int]$BudgetMib = 6144
)

$ErrorActionPreference = 'Stop'
$root = Split-Path -Parent $PSScriptRoot
if (-not $Exe) { $Exe = Join-Path $root 'target\release\freemind-rs.exe' }
if (-not $OutDir) { $OutDir = Join-Path $root 'target\perf' }
$Exe = [System.IO.Path]::GetFullPath($Exe)
$OutDir = [System.IO.Path]::GetFullPath($OutDir)
if (-not (Test-Path -LiteralPath $Exe)) {
    throw "找不到 $Exe；请先运行 cargo build --release --locked --features perf"
}
$sizesParsed = [System.Collections.Generic.List[int]]::new()
foreach ($entry in $Sizes) {
    foreach ($part in ($entry -split ',')) {
        if ($part.Trim()) { $sizesParsed.Add([int]$part.Trim()) }
    }
}
if ($sizesParsed.Count -eq 0) { throw "Sizes 不能为空" }
$Sizes = $sizesParsed.ToArray()
$treesDir = Join-Path $OutDir 'trees'
$logsDir = Join-Path $OutDir 'logs'
$appDataDir = Join-Path $OutDir 'appdata'
New-Item -ItemType Directory -Force -Path $treesDir, $logsDir, $appDataDir | Out-Null

function Invoke-Captured {
    param(
        [string]$FilePath,
        [string[]]$ArgumentList,
        [int]$TimeoutSec,
        [hashtable]$Environment = @{}
    )
    $psi = [System.Diagnostics.ProcessStartInfo]::new()
    $psi.FileName = $FilePath
    foreach ($argument in $ArgumentList) { $psi.ArgumentList.Add($argument) }
    $psi.UseShellExecute = $false
    $psi.RedirectStandardOutput = $true
    $psi.RedirectStandardError = $true
    $psi.CreateNoWindow = $true
    foreach ($key in $Environment.Keys) {
        $psi.EnvironmentVariables[$key] = [string]$Environment[$key]
    }
    $process = [System.Diagnostics.Process]::new()
    $process.StartInfo = $psi
    $timer = [System.Diagnostics.Stopwatch]::StartNew()
    [void]$process.Start()
    $stdoutTask = $process.StandardOutput.ReadToEndAsync()
    $stderrTask = $process.StandardError.ReadToEndAsync()
    $exited = $process.WaitForExit($TimeoutSec * 1000)
    if (-not $exited) {
        try { $process.Kill($true) } catch { }
    }
    if ($exited) { $process.WaitForExit() }
    $timer.Stop()
    $stdout = $stdoutTask.GetAwaiter().GetResult()
    $stderr = $stderrTask.GetAwaiter().GetResult()
    $exitCode = if ($exited) { $process.ExitCode } else { -999 }
    $process.Dispose()
    [pscustomobject]@{
        Exited = $exited
        ExitCode = $exitCode
        WallMs = [math]::Round($timer.Elapsed.TotalMilliseconds)
        Stdout = $stdout
        Stderr = $stderr
    }
}

function Write-ScenarioLog {
    param(
        [string]$Path,
        [string]$Mode,
        [string]$Shape,
        [int]$Nodes,
        [object]$Result,
        [string]$Extra
    )
    $lines = @(
        "mode=$Mode shape=$Shape nodes=$Nodes"
        "exited=$($Result.Exited) exit_code=$($Result.ExitCode) wall_ms=$($Result.WallMs)"
        $Extra
        '--- stdout ---'
        $Result.Stdout.TrimEnd()
        '--- stderr ---'
        $Result.Stderr.TrimEnd()
    )
    Set-Content -LiteralPath $Path -Value ($lines -join "`n") -Encoding utf8NoBOM
}

$rows = [System.Collections.Generic.List[object]]::new()
$treePaths = @{}
foreach ($shape in @('wide', 'deep')) {
    foreach ($nodes in $Sizes) {
        $treePaths["$shape-$nodes"] = Join-Path $treesDir "$shape-$nodes.mm"
    }
}

if ($Mode -in @('both', 'headless')) {
    foreach ($shape in @('wide', 'deep')) {
        foreach ($nodes in $Sizes) {
            $treePath = $treePaths["$shape-$nodes"]
            $arguments = @(
                '--perf', $shape, "$nodes",
                '--write', $treePath,
                '--budget-mib', "$BudgetMib"
            )
            Write-Host "[headless] $shape $nodes ..."
            $result = Invoke-Captured -FilePath $Exe -ArgumentList $arguments -TimeoutSec $HeadlessTimeoutSec
            $logPath = Join-Path $logsDir "headless-$shape-$nodes.txt"
            Write-ScenarioLog -Path $logPath -Mode 'headless' -Shape $shape -Nodes $nodes -Result $result -Extra "warmup=n/a frames=n/a"
            $rows.Add([pscustomobject]@{
                mode = 'headless'; shape = $shape; nodes = $nodes
                exit_code = $result.ExitCode; timed_out = -not $result.Exited
                wall_ms = $result.WallMs
                metrics = (($result.Stdout -replace "`r?`n", ' | ').Trim())
            })
            Write-Host "  exit=$($result.ExitCode) wall=$($result.WallMs)ms"
        }
    }
}

if ($Mode -in @('both', 'gui')) {
    $guiEnv = @{ APPDATA = $appDataDir }
    foreach ($shape in @('wide', 'deep')) {
        foreach ($nodes in $Sizes) {
            $treePath = $treePaths["$shape-$nodes"]
            $arguments = @(
                '--perf-gui', $shape, "$nodes",
                '--write', $treePath,
                '--warmup', "$GuiWarmup",
                '--frames', "$GuiFrames"
            )
            Write-Host "[gui] $shape $nodes ..."
            $result = Invoke-Captured -FilePath $Exe -ArgumentList $arguments -TimeoutSec $GuiTimeoutSec -Environment $guiEnv
            $logPath = Join-Path $logsDir "gui-$shape-$nodes.txt"
            Write-ScenarioLog -Path $logPath -Mode 'gui' -Shape $shape -Nodes $nodes -Result $result -Extra "warmup=$GuiWarmup frames=$GuiFrames appdata=$appDataDir"
            $rows.Add([pscustomobject]@{
                mode = 'gui'; shape = $shape; nodes = $nodes
                exit_code = $result.ExitCode; timed_out = -not $result.Exited
                wall_ms = $result.WallMs
                metrics = (($result.Stdout -replace "`r?`n", ' | ').Trim())
            })
            Write-Host "  exit=$($result.ExitCode) wall=$($result.WallMs)ms"
        }
    }
}

$summaryPath = Join-Path $OutDir 'summary.csv'
$rows | Export-Csv -LiteralPath $summaryPath -NoTypeInformation -Encoding utf8NoBOM
Write-Host "结果日志：$logsDir"
Write-Host "汇总：$summaryPath"
