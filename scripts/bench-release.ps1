param(
    [string]$ExePath = "target/x86_64-pc-windows-msvc/release/sparkclip.exe",
    [string]$CargoRunner = "",
    [string]$MarkdownOut = "",
    [double]$MaxExeMb = 13.5,
    [double]$MaxIdleRamMb = 18.0,
    [double]$MaxIdleCpuMs = 100.0
)

$ErrorActionPreference = 'Stop'

if (-not (Test-Path $ExePath)) {
    throw "Release binary not found at: $ExePath"
}

$exeItem = Get-Item $ExePath
$exeMb = [math]::Round($exeItem.Length / 1MB, 2)

$tempRoot = Join-Path ([IO.Path]::GetTempPath()) ("sparkclip_bench_" + [Guid]::NewGuid().ToString("N"))
$dataDir = Join-Path $tempRoot "data"
$configDir = Join-Path $tempRoot "config"
New-Item -ItemType Directory -Force -Path $dataDir, $configDir | Out-Null

@"
history_limit = 1000
retention_days = 0
ignore_passwords = true
excluded_apps = []
check_updates = false
"@ | Set-Content -Path (Join-Path $configDir "config.toml") -Encoding UTF8

function Extract-Metric([string[]]$Lines, [string]$Key) {
    foreach ($line in $Lines) {
        if ($line -match ("^" + [regex]::Escape($Key) + "=([0-9.]+)")) {
            return $Matches[1]
        }
    }
    return $null
}

function Format-Check([Nullable[double]]$Val, [double]$Budget, [bool]$Inclusive = $false) {
    if ($null -eq $Val) { return "FAIL" }
    if ($Inclusive) {
        return $(if ($Val -le $Budget) { "PASS" } else { "FAIL" })
    }
    return $(if ($Val -lt $Budget) { "PASS" } else { "FAIL" })
}

$prevSeed = $env:SPARKCLIP_BENCH_SEED_DIR
$prevData = $env:SPARKCLIP_DATA_DIR
$prevCfg  = $env:SPARKCLIP_CONFIG_DIR
$prevNocap = $env:RUST_TEST_NOCAPTURE

try {
    $env:SPARKCLIP_BENCH_SEED_DIR = $dataDir
    $env:RUST_TEST_NOCAPTURE = "1"
    Write-Host ">>> Running 1000-item / 200-screenshot regression benchmark & seeding DB..."
    # Temporarily relax ErrorActionPreference because Cargo writes normal progress to stderr (triggers NativeCommandError in WinPS 5.1 under Stop + 2>&1)
    $prevEap = $ErrorActionPreference
    $ErrorActionPreference = 'Continue'
    try {
        if ($CargoRunner -and (Test-Path $CargoRunner)) {
            $testOut = & powershell -NoProfile -ExecutionPolicy Bypass -File $CargoRunner test --release --locked stress_1000_items_regression 2>&1
        } else {
            $testOut = & cargo test --release --locked stress_1000_items_regression -- --nocapture 2>&1
        }
        $testExit = $LASTEXITCODE
    } finally {
        $ErrorActionPreference = $prevEap
    }
    $testLines = $testOut | ForEach-Object { $_.ToString() }
    if ($testExit -ne 0) {
        $testLines | ForEach-Object { Write-Host $_ }
        throw "stress_1000_items_regression failed with exit code $testExit"
    }

    $dbLoadRaw   = Extract-Metric $testLines "STRESS_1000_DB_LOAD_MS"
    $sumRamRaw   = Extract-Metric $testLines "STRESS_1000_SUMMARIES_RAM_KB"
    $deepRaw     = Extract-Metric $testLines "STRESS_1000_DEEP_SEARCH_MS"
    $cyrRaw      = Extract-Metric $testLines "STRESS_1000_CYRILLIC_SEARCH_MS"
    $decode4kRaw = Extract-Metric $testLines "STRESS_4K_PNG_DECODE_MS"
    $maxMntRaw   = Extract-Metric $testLines "STRESS_1000_MAX_MOUNTED_ROWS"

    [Nullable[double]]$dbLoadVal = if ($dbLoadRaw) { [double]$dbLoadRaw } else { $null }
    [Nullable[double]]$sumRamVal = if ($sumRamRaw) { [double]$sumRamRaw } else { $null }
    [Nullable[double]]$deepVal   = if ($deepRaw)   { [double]$deepRaw }   else { $null }
    [Nullable[double]]$cyrVal    = if ($cyrRaw)    { [double]$cyrRaw }    else { $null }
    [Nullable[double]]$maxMntVal = if ($maxMntRaw) { [double]$maxMntRaw } else { $null }

    $dbLoadMs   = if ($dbLoadRaw)   { $dbLoadRaw }   else { "n/a" }
    $sumRamKb   = if ($sumRamRaw)   { $sumRamRaw }   else { "n/a" }
    $deepMs     = if ($deepRaw)     { $deepRaw }     else { "n/a" }
    $cyrMs      = if ($cyrRaw)      { $cyrRaw }      else { "n/a" }
    $decode4kMs = if ($decode4kRaw) { $decode4kRaw } else { "n/a" }
    $maxMounted = if ($maxMntRaw)   { $maxMntRaw }   else { "n/a" }

    $dbMb = [math]::Round((Get-Item (Join-Path $dataDir "history.db")).Length / 1MB, 2)

    $env:SPARKCLIP_BENCH_SEED_DIR = $null
    $env:SPARKCLIP_DATA_DIR = $dataDir
    $env:SPARKCLIP_CONFIG_DIR = $configDir

    $proc = Start-Process -FilePath $exeItem.FullName -ArgumentList "--minimized" -PassThru
    try {
        Start-Sleep -Seconds 2
        $proc.Refresh()
        if ($proc.HasExited) {
            throw "SparkClip exited prematurely with code $($proc.ExitCode)"
        }
        $t0Cpu = $proc.TotalProcessorTime.TotalMilliseconds
        Start-Sleep -Seconds 2
        $proc.Refresh()
        $t1Cpu = $proc.TotalProcessorTime.TotalMilliseconds

        $idleCpuMs = [math]::Round(($t1Cpu - $t0Cpu), 2)
        $privMb    = [math]::Round($proc.PrivateMemorySize64 / 1MB, 2)
        $wsMb      = [math]::Round($proc.WorkingSet64 / 1MB, 2)
    } finally {
        if ($proc -and -not $proc.HasExited) {
            Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
            Start-Sleep -Milliseconds 200
        }
    }

    $failures = @()
    if ($exeMb -gt $MaxExeMb) { $failures += "EXE size ${exeMb} MB > ${MaxExeMb} MB" }
    if ($privMb -gt $MaxIdleRamMb) { $failures += "Idle Private RAM ${privMb} MB > ${MaxIdleRamMb} MB" }
    if ($idleCpuMs -gt $MaxIdleCpuMs) { $failures += "2s Idle CPU ${idleCpuMs} ms > ${MaxIdleCpuMs} ms" }
    if ($null -eq $dbLoadVal -or $dbLoadVal -ge 250.0) { $failures += "list_summaries() ${dbLoadMs} ms >= 250 ms" }
    if ($null -eq $sumRamVal -or $sumRamVal -ge 1024.0) { $failures += "Summaries RAM ${sumRamKb} KB >= 1024 KB" }
    if ($null -eq $deepVal -or $deepVal -ge 100.0) { $failures += "ASCII deep search ${deepMs} ms >= 100 ms" }
    if ($null -eq $cyrVal -or $cyrVal -ge 100.0) { $failures += "Cyrillic 100KB deep search ${cyrMs} ms >= 100 ms" }
    if ($null -eq $maxMntVal -or $maxMntVal -gt 25.0) { $failures += "Simulated mounted rows ${maxMounted} > 25" }

    $statusText = if ($failures.Count -eq 0) { "PASS" } else { "FAIL (" + ($failures -join "; ") + ")" }

    $report = @"
### SparkClip 1000-Item Release Benchmark (200 PNG Screenshots + 50x100KB Blobs)

| Metric | Measured | Budget | Status |
|---|---:|---:|---|
| Binary size (``sparkclip.exe``) | ${exeMb} MB | <= ${MaxExeMb} MB | $(Format-Check $exeMb $MaxExeMb $true) |
| Idle Private RAM (live process, 1000 items / ${dbMb} MB DB) | ${privMb} MB | <= ${MaxIdleRamMb} MB | $(Format-Check $privMb $MaxIdleRamMb $true) |
| Idle Working Set (live process) | ${wsMb} MB | - | Info |
| 2s Idle CPU Time (live process) | ${idleCpuMs} ms | <= ${MaxIdleCpuMs} ms | $(Format-Check $idleCpuMs $MaxIdleCpuMs $true) |
| ``list_summaries()`` Load (measured SQLite, 1000 items) | ${dbLoadMs} ms | < 250 ms | $(Format-Check $dbLoadVal 250.0 $false) |
| In-RAM Summaries String Footprint (measured Rust structs) | ${sumRamKb} KB | < 1024 KB | $(Format-Check $sumRamVal 1024.0 $false) |
| Deep Search inside 100KB Blobs (ASCII, measured SQLite) | ${deepMs} ms | < 100 ms | $(Format-Check $deepVal 100.0 $false) |
| Deep Search inside >=100KB Blob (Cyrillic, measured SQLite) | ${cyrMs} ms | < 100 ms | $(Format-Check $cyrVal 100.0 $false) |
| 4K (3840x2160) PNG -> DIB Decode (measured Rust codec) | ${decode4kMs} ms | - | Info |
| Max Mounted UI Rows (viewport math simulation) | ${maxMounted} / 1000 | <= 25 | $(Format-Check $maxMntVal 25.0 $true) |

Overall budget check: **${statusText}**
"@

    Write-Output $report
    if ($env:GITHUB_STEP_SUMMARY) {
        Add-Content -Path $env:GITHUB_STEP_SUMMARY -Value "`n$report`n" -Encoding UTF8
    }
    if ($MarkdownOut) {
        $parentDir = Split-Path -Parent $MarkdownOut
        if ($parentDir) { New-Item -ItemType Directory -Force -Path $parentDir | Out-Null }
        Set-Content -Path $MarkdownOut -Value $report -Encoding UTF8
    }

    if ($failures.Count -gt 0) {
        throw "Benchmark regression budget failed: $($failures -join '; ')"
    }
} finally {
    $env:SPARKCLIP_BENCH_SEED_DIR = $prevSeed
    $env:SPARKCLIP_DATA_DIR = $prevData
    $env:SPARKCLIP_CONFIG_DIR = $prevCfg
    $env:RUST_TEST_NOCAPTURE = $prevNocap
    Remove-Item -Path $tempRoot -Recurse -Force -ErrorAction SilentlyContinue
}
