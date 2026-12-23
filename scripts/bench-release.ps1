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
check_updates = false
"@ | Set-Content -Path (Join-Path $configDir "config.toml") -Encoding UTF8

function Extract-Metric([string[]]$Lines, [string]$Key) {
    foreach ($line in $Lines) {
        if ($line -match ("^" + [regex]::Escape($Key) + "=([0-9.]+)")) {
            return $Matches[1]
        }
    }
    return "n/a"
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

    $dbLoadMs   = Extract-Metric $testLines "STRESS_1000_DB_LOAD_MS"
    $sumRamKb   = Extract-Metric $testLines "STRESS_1000_SUMMARIES_RAM_KB"
    $deepMs     = Extract-Metric $testLines "STRESS_1000_DEEP_SEARCH_MS"
    $cyrMs      = Extract-Metric $testLines "STRESS_1000_CYRILLIC_SEARCH_MS"
    $decode4kMs = Extract-Metric $testLines "STRESS_4K_PNG_DECODE_MS"
    $maxMounted = Extract-Metric $testLines "STRESS_1000_MAX_MOUNTED_ROWS"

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

    $statusText = if ($failures.Count -eq 0) { "PASS" } else { "FAIL (" + ($failures -join "; ") + ")" }

    $report = @"
### SparkClip 1000-Item Release Benchmark (200 PNG Screenshots + 50x100KB Blobs)

| Metric | Measured | Budget | Status |
|---|---:|---:|---|
| Binary size (``sparkclip.exe``) | ${exeMb} MB | <= ${MaxExeMb} MB | $(if ($exeMb -le $MaxExeMb) { "PASS" } else { "FAIL" }) |
| Idle Private RAM (1000 items / ${dbMb} MB DB) | ${privMb} MB | <= ${MaxIdleRamMb} MB | $(if ($privMb -le $MaxIdleRamMb) { "PASS" } else { "FAIL" }) |
| Idle Working Set | ${wsMb} MB | - | Info |
| 2s Idle CPU Time | ${idleCpuMs} ms | <= ${MaxIdleCpuMs} ms | $(if ($idleCpuMs -le $MaxIdleCpuMs) { "PASS" } else { "FAIL" }) |
| ``list_summaries()`` Load (1000 items) | ${dbLoadMs} ms | < 250 ms | PASS |
| In-RAM Summaries String Footprint | ${sumRamKb} KB | < 1024 KB | PASS |
| Deep Search inside 100KB Blobs (ASCII) | ${deepMs} ms | < 100 ms | PASS |
| Deep Search inside 100KB Blobs (Cyrillic) | ${cyrMs} ms | < 100 ms | PASS |
| 4K (3840x2160) PNG -> DIB Decode | ${decode4kMs} ms | - | Info |
| Max Mounted UI Rows (Virtualized) | ${maxMounted} / 1000 | <= 25 | PASS |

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
