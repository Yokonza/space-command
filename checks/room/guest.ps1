# Runs inside the test room (room.ps1) as its signed-in user. The screen is ours in here, so this is the one place that
# opens the screen turn by itself; anywhere else it ends at once.
$ErrorActionPreference = 'Stop'
if ($env:USERNAME -ne 'WDAGUtilityAccount' -or -not (Test-Path 'C:\room\in\list.json')) { 'only inside the test room'; exit 9 }
$ProgressPreference = 'SilentlyContinue'
$out = 'C:\room\out'
$list = Get-Content -Raw 'C:\room\in\list.json' | ConvertFrom-Json
$state = [ordered]@{ finished = $false; error = $null; screen = ''; windows = "$([Environment]::OSVersion.Version)"; edge = 'missing'; jobs = @() }
function Save {
    $state | ConvertTo-Json -Depth 6 | Set-Content "$out\results.tmp" -Encoding UTF8
    # The host reads results.json all the time, and it cannot be replaced during a read.
    for ($i = 1; ; $i++) { try { Move-Item "$out\results.tmp" "$out\results.json" -Force; return } catch { if ($i -ge 100) { throw }; Start-Sleep -Milliseconds 70 } }
}

# One test program, its output in a file. Whatever it leaves open ends with it: in here nothing belongs to a person.
function Run($exe, $arguments, $log, [int]$seconds) {
    $before = @(Get-Process | ForEach-Object { $_.Id })
    $psi = New-Object System.Diagnostics.ProcessStartInfo "$env:SystemRoot\System32\cmd.exe", "/d /s /c `"`"$exe`" $arguments > `"$log`" 2>&1`""
    $psi.WorkingDirectory = "$($list.source)\hands"; $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    $ended = $p.WaitForExit($seconds * 1000)
    if (-not $ended) { & "$env:SystemRoot\System32\taskkill.exe" /f /t /pid $p.Id | Out-Null }
    Get-Process space-command, msedgewebview2, testwin, sc-hands, msedge, notepad, mspaint, SystemSettings -ErrorAction SilentlyContinue | Where-Object { $before -notcontains $_.Id } | Stop-Process -Force -ErrorAction SilentlyContinue
    $r = @{ ended = $ended; code = $(if ($ended) { $p.ExitCode }); finished = $false; passed = 0; skipped = 0; names = @() }
    # The names come from the last "failures:" list: a test's own words can stand between "test x ..." and "FAILED".
    $in = $false
    # Shared: something the test left behind may still hold it for a moment.
    $file = New-Object IO.StreamReader ([IO.File]::Open($log, 'Open', 'Read', 'ReadWrite'))
    $lines = $file.ReadToEnd() -split "`r?`n"
    $file.Close()
    foreach ($l in $lines) {
        if ($l -match '^test result: \w+\. (\d+) passed; (\d+) failed') { $r.passed = [int]$Matches[1]; $r.finished = $true; $in = $false }
        elseif ($l -eq 'failures:') { $in = $true; $r.names = @() }
        elseif ($in -and $l -match '^ {4}(\S+)$') { $r.names += $Matches[1] }
        if ($l -match 'skipped \S+: screen test') { $r.skipped++ }
    }
    $r
}

try {
    # The tests were built with full paths, and Windows cannot name a program that runs from a mapped folder. So the
    # same letter gets a real disk in here, a file of the room, and each program is copied to where it was built.
    $drive = $list.drive
    "create vdisk file=C:\room.vhdx maximum=8000 type=expandable`nattach vdisk`ncreate partition primary`nformat fs=ntfs quick`nassign letter=$($drive[0])" | Set-Content C:\disk.txt -Encoding ASCII
    diskpart /s C:\disk.txt | Set-Content "$out\disk.txt"
    if (-not (Test-Path "$drive\")) { throw "no disk $drive, see disk.txt" }
    function Bring($exe) { New-Item -ItemType Directory -Force (Split-Path $exe) | Out-Null; Copy-Item "C:\room\built\$($exe.Substring(3))" $exe -Force }
    $list.programs | ForEach-Object { Bring $_ }
    # Node, and the libraries a test program of the voice starts with.
    $list.programs | Where-Object { $_ -like '*\node.exe' -or $_ -like '*.dll' } | ForEach-Object { Split-Path $_ } | Select-Object -Unique | ForEach-Object { $env:Path += ";$_" }
    $src = $list.source
    if (-not (Test-Path $src.Substring(0, 3))) { New-Item -ItemType Directory C:\room-d | Out-Null; subst $src.Substring(0, 2) C:\room-d }
    New-Item -ItemType Directory -Force "$src\hands", "$src\checks" | Out-Null
    Copy-Item C:\room\in\checks\* "$src\checks" -Recurse
    $edge = 'C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe'
    if (Test-Path $edge) { $state.edge = (Get-Item $edge).VersionInfo.ProductVersion }
    # A new PC's Edge would show its welcome pages and stay in the background.
    $key = 'HKLM:\SOFTWARE\Policies\Microsoft\Edge'
    New-Item $key -Force | Out-Null
    foreach ($v in @('HideFirstRunExperience', 1), @('StartupBoostEnabled', 0), @('BackgroundModeEnabled', 0)) { Set-ItemProperty $key $v[0] $v[1] -Type DWord }

    Add-Type -AssemblyName System.Windows.Forms
    $end = (Get-Date).AddSeconds(60)
    do {
        $s = [System.Windows.Forms.SystemInformation]::PrimaryMonitorSize
        $state.screen = "$($s.Width)x$($s.Height)"
        "$($state.screen) $(Get-Date -Format ss)" | Set-Content "$out\size.txt"
        Start-Sleep -Seconds 3
    } while (($s.Width -lt 1900 -or $s.Height -lt 1000) -and (Get-Date) -lt $end)
    Save

    $env:SC_SCREEN_TURN = '1'
    $env:SC_THEIRS = '[]'  # in here no program is a person's
    if (Test-Path C:\room\webview) {
        # A copy: from the mapped folder it does not start. Its page processes run in a container that must read it.
        & "$env:SystemRoot\System32\robocopy.exe" C:\room\webview C:\webview /e /mt:16 /njh /njs /ndl /nfl /np | Out-Null
        & "$env:SystemRoot\System32\icacls.exe" C:\webview /grant '*S-1-15-2-1:(OI)(CI)(RX)' '*S-1-15-2-2:(OI)(CI)(RX)' /q | Out-Null
        $env:WEBVIEW2_BROWSER_EXECUTABLE_FOLDER = 'C:\webview'
    }
    $skip = @(Get-Content C:\room\in\cannot.txt | Where-Object { $_ -match '^(\S+): ' } | ForEach-Object { "--skip $(($_ -split ': ')[0])" }) -join ' '
    # Whole names, so leaving out "paint" leaves out nothing else.
    if (-not $list.test) { $skip += ' --exact' }
    foreach ($job in $list.jobs) {
        $t = Get-Date
        Bring $job.exe
        $r = Run $job.exe "$($job.first) $($list.test) --include-ignored --test-threads=1 $skip" "$out\$($job.name).txt" 1200
        $row = [ordered]@{ name = $job.name; passed = $r.passed; failed = $r.names.Count; alone = @(); real = @(); seconds = 0; problem = $null }
        if (-not $r.ended) { $row.problem = 'stopped after 20 minutes' }
        elseif (-not $r.finished) { $row.problem = "ended with code $($r.code) and no result" }
        elseif ($r.skipped) { $row.problem = "$($r.skipped) screen tests skipped themselves" }
        # Each failure once more, alone: passing then is written down as "alone", never as a plain pass.
        foreach ($n in $r.names) {
            # A measure has its repeats in itself; a better second try would only hide a bad one.
            if ($job.name -eq 'idle') { $row.real += $n; continue }
            $x = Run $job.exe "$($job.first) --exact $n --include-ignored" "$out\$($job.name)-again-$($n -replace '\W', '_').txt" 300
            if ($x.code -eq 0 -and $x.passed -eq 1) { $row.alone += $n } else { $row.real += $n }
        }
        Remove-Item $job.exe -Force -ErrorAction SilentlyContinue
        $row.seconds = [int]((Get-Date) - $t).TotalSeconds
        $state.jobs += [pscustomobject]$row
        Save
    }
    $state.finished = $true
}
catch { $state.error = "$($_.Exception.Message) $($_.InvocationInfo.PositionMessage)" }
Save
