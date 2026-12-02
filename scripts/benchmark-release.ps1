param(
    [string]$ExePath = "src-tauri\target\release\rustapi.exe",
    [int]$Runs = 5,
    [int]$IdleSeconds = 4
)

$ErrorActionPreference = "Stop"

function Format-MiB([double]$Bytes) {
    return "{0:N2} MiB" -f ($Bytes / 1MB)
}

function Get-Median([double[]]$Values) {
    $sorted = $Values | Sort-Object
    $count = $sorted.Count
    if ($count -eq 0) { return 0 }
    $mid = [int][Math]::Floor($count / 2)
    if ($count % 2 -eq 1) { return $sorted[$mid] }
    return ($sorted[$mid - 1] + $sorted[$mid]) / 2.0
}

function Get-ProcessTreeInfo([int]$RootPid) {
    $all = Get-CimInstance Win32_Process | Select-Object ProcessId, ParentProcessId, Name, CommandLine
    $visited = New-Object System.Collections.Generic.HashSet[int]
    $queue = New-Object System.Collections.Generic.Queue[int]
    $byPid = @{}
    foreach ($p in $all) {
        $byPid[[int]$p.ProcessId] = $p
    }
    [void]$visited.Add($RootPid)
    $queue.Enqueue($RootPid)

    while ($queue.Count -gt 0) {
        $curr = $queue.Dequeue()
        foreach ($p in $all) {
            if ($p.ParentProcessId -eq $curr -and $visited.Add([int]$p.ProcessId)) {
                $queue.Enqueue([int]$p.ProcessId)
            }
        }
    }

    $result = @()
    foreach ($pidItem in $visited) {
        if ($byPid.ContainsKey($pidItem)) {
            $result += $byPid[$pidItem]
        }
    }
    return $result
}

$resolvedExe = Resolve-Path $ExePath -ErrorAction Stop
Write-Host "=== RustAPI Release Footprint & Desktop Benchmark ===" -ForegroundColor Cyan
Write-Host "Target Binary: $resolvedExe"

$exeInfo = Get-Item $resolvedExe
Write-Host ("  rustapi.exe : {0} ({1:N0} bytes)" -f (Format-MiB $exeInfo.Length), $exeInfo.Length)

$nsisPath = "src-tauri\target\release\bundle\nsis\RustAPI_0.1.0_x64-setup.exe"
$latestBundleTime = $null
if (Test-Path $nsisPath) {
    $n = Get-Item $nsisPath
    Write-Host ("  NSIS setup  : {0} ({1:N0} bytes)" -f (Format-MiB $n.Length), $n.Length)
    $latestBundleTime = $n.LastWriteTimeUtc
}
$msiPath = "src-tauri\target\release\bundle\msi\RustAPI_0.1.0_x64_en-US.msi"
if (Test-Path $msiPath) {
    $m = Get-Item $msiPath
    Write-Host ("  MSI package : {0} ({1:N0} bytes)" -f (Format-MiB $m.Length), $m.Length)
    if (-not $latestBundleTime -or $m.LastWriteTimeUtc -gt $latestBundleTime) {
        $latestBundleTime = $m.LastWriteTimeUtc
    }
}
if ($latestBundleTime -and ($exeInfo.LastWriteTimeUtc - $latestBundleTime).TotalSeconds -gt 60) {
    Write-Warning "rustapi.exe is newer than the Tauri installers. If you ran 'cargo test --release' recently, Cargo overwrites target\release\rustapi.exe without Tauri's embedded frontend (custom-protocol). Re-run 'npm.cmd run tauri build' first for accurate UI RAM benchmarks!"
}

Write-Host ""
Write-Host "Running $Runs startup & idle RAM samples (${IdleSeconds}s settle each)..." -ForegroundColor Cyan
Write-Host "  (PrivWS = Windows Task Manager 'Memory' excluding shared DLL double-counting; Commit = Private Bytes)" -ForegroundColor DarkGray

$startupMsList = @()
$rustPrivWsList = @()
$rustCommitList = @()
$rendererPrivWsList = @()
$rendererCommitList = @()
$wvPrivWsList = @()
$wvCommitList = @()
$totalPrivWsList = @()
$totalCommitList = @()

for ($i = 1; $i -le $Runs; $i++) {
    $sw = [System.Diagnostics.Stopwatch]::StartNew()
    $proc = Start-Process -FilePath $resolvedExe -PassThru

    # Wait until main Win32 window handle appears and message loop becomes idle (timeout 10s)
    $deadline = [DateTime]::UtcNow.AddSeconds(10)
    $ready = $false
    while ([DateTime]::UtcNow -lt $deadline) {
        if ($proc.HasExited) { break }
        $proc.Refresh()
        if ($proc.MainWindowHandle -ne [IntPtr]::Zero) {
            try { [void]$proc.WaitForInputIdle(1000) } catch {}
            $ready = $true
            break
        }
        Start-Sleep -Milliseconds 15
    }
    if (-not $ready -and -not $proc.HasExited) {
        try { [void]$proc.WaitForInputIdle(2000) } catch {}
    }
    $sw.Stop()
    $startupMs = [Math]::Round($sw.Elapsed.TotalMilliseconds, 1)

    Start-Sleep -Seconds $IdleSeconds

    $rustPrivWs = 0.0
    $rustCommit = 0.0
    $rendererPrivWs = 0.0
    $rendererCommit = 0.0
    $wvPrivWs = 0.0
    $wvCommit = 0.0

    if (-not $proc.HasExited) {
        $treeInfos = Get-ProcessTreeInfo -RootPid $proc.Id
        $pidSet = New-Object System.Collections.Generic.HashSet[int]
        foreach ($info in $treeInfos) { [void]$pidSet.Add([int]$info.ProcessId) }

        # Query Private Working Set (Task Manager 'Memory' metric) across all tree PIDs
        $perfByPid = @{}
        try {
            $perfRows = Get-CimInstance Win32_PerfFormattedData_PerfProc_Process | Where-Object {
                $pidSet.Contains([int]$_.IDProcess)
            }
            foreach ($row in $perfRows) {
                $perfByPid[[int]$row.IDProcess] = [double]$row.WorkingSetPrivate
            }
        } catch {}

        foreach ($info in $treeInfos) {
            $pidItem = [int]$info.ProcessId
            try {
                $pObj = Get-Process -Id $pidItem -ErrorAction Stop
                $privWs = if ($perfByPid.ContainsKey($pidItem)) { $perfByPid[$pidItem] } else { [double]$pObj.WorkingSet64 }
                $commit = [double]$pObj.PrivateMemorySize64
                if ($pidItem -eq $proc.Id) {
                    $rustPrivWs += $privWs
                    $rustCommit += $commit
                } elseif ($pObj.ProcessName -like "*webview2*") {
                    $wvPrivWs += $privWs
                    $wvCommit += $commit
                    if ($info.CommandLine -match '--type=renderer') {
                        $rendererPrivWs += $privWs
                        $rendererCommit += $commit
                    }
                }
            } catch {}
        }

        # Clean shutdown so PRAGMA optimize / RunEvent::Exit runs normally
        try {
            if ($proc.MainWindowHandle -ne [IntPtr]::Zero) {
                [void]$proc.CloseMainWindow()
                if (-not $proc.WaitForExit(3000)) {
                    Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
                }
            } else {
                Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
            }
        } catch {
            Stop-Process -Id $proc.Id -Force -ErrorAction SilentlyContinue
        }
    }

    # Wait briefly for WebView2 children to exit cleanly before next sample
    Start-Sleep -Milliseconds 600

    $totalPrivWs = $rustPrivWs + $wvPrivWs
    $totalCommit = $rustCommit + $wvCommit

    $startupMsList += $startupMs
    $rustPrivWsList += ($rustPrivWs / 1MB)
    $rustCommitList += ($rustCommit / 1MB)
    $rendererPrivWsList += ($rendererPrivWs / 1MB)
    $rendererCommitList += ($rendererCommit / 1MB)
    $wvPrivWsList += ($wvPrivWs / 1MB)
    $wvCommitList += ($wvCommit / 1MB)
    $totalPrivWsList += ($totalPrivWs / 1MB)
    $totalCommitList += ($totalCommit / 1MB)

    Write-Host ("  Run {0}/{1}: window={2,6:N1} ms | Rust={3,4:N1} MiB (Commit {4,4:N1}) | Renderer={5,4:N1} MiB | WebView2={6,5:N1} MiB | Total PrivWS={7,5:N1} MiB (Commit {8,5:N1})" -f `
        $i, $Runs, $startupMs, ($rustPrivWs / 1MB), ($rustCommit / 1MB), ($rendererPrivWs / 1MB), ($wvPrivWs / 1MB), ($totalPrivWs / 1MB), ($totalCommit / 1MB))
}

Write-Host ""
Write-Host "=== Summary (Median across $Runs runs) ===" -ForegroundColor Green
$minStart = ($startupMsList | Measure-Object -Minimum).Minimum
$maxStart = ($startupMsList | Measure-Object -Maximum).Maximum
$medStart = Get-Median $startupMsList
Write-Host ("  Window Ready Latency  : median={0:N1} ms (min={1:N1} ms, max={2:N1} ms; Run 1 cold={3:N1} ms)" -f $medStart, $minStart, $maxStart, $startupMsList[0])
Write-Host ("  Rust Host Idle RAM    : PrivWS={0:N2} MiB | Commit={1:N2} MiB" -f (Get-Median $rustPrivWsList), (Get-Median $rustCommitList))
Write-Host ("  WebView2 Renderer RAM : PrivWS={0:N2} MiB | Commit={1:N2} MiB" -f (Get-Median $rendererPrivWsList), (Get-Median $rendererCommitList))
Write-Host ("  WebView2 All Procs    : PrivWS={0:N2} MiB | Commit={1:N2} MiB" -f (Get-Median $wvPrivWsList), (Get-Median $wvCommitList))
Write-Host ("  Combined Idle RAM     : PrivWS={0:N2} MiB | Commit={1:N2} MiB" -f (Get-Median $totalPrivWsList), (Get-Median $totalCommitList))
