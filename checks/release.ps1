# Release rehearsal, one command, safe to run again: .\checks\release.ps1
# Builds everything and runs every test, then puts the setup and the portable zip in D:\build\SpaceCommand-test for the
# owner. Nothing goes online and site\ is not touched. Ends with one table. Nothing of it opens a window, our app or a setup on this desktop: what needs a screen runs
# in the test room (checks\room\room.ps1; 12 GB free on C: and no sandbox open).
$ErrorActionPreference = 'Continue'
$env:CARGO_BUILD_JOBS = 2
$env:CARGO_TARGET_DIR = 'D:/sc-main-target'  # the parent's warm build folder
$root = Resolve-Path "$PSScriptRoot\.."
# No test may ever start a real coding agent: these stand first under their names (as in D:\build\logs\team.sh).
if (-not (Test-Path 'E:\sc-fake-agents\codex.cmd')) { throw 'the stand-in coding agents are missing: E:\sc-fake-agents' }
$env:PATH = "E:\sc-fake-agents;$env:PATH"
Set-Location $root
foreach ($need in @('D', 40), @('C', 15)) {  # the build and its room; asked before anything is emptied
    $free = [math]::Floor((Get-PSDrive $need[0]).Free / 1GB)
    if ($free -lt $need[1]) { throw "$($need[0]): has only $free GB free and a release needs $($need[1]), so nothing was emptied or built" }
}
# The update notes are the first lines of the changelog: without its own part they would tell of the version before.
$version = ((Get-Content Cargo.toml) -match '^version\s*=' | Select-Object -First 1) -replace '.*"(.+)".*', '$1'
# app\release.ps1 and tauri.release.json read target\..., so target must be the same folder as CARGO_TARGET_DIR.
$want = 'D:\sc-main-target'
. "$PSScriptRoot\script_lib.ps1"
# A file somebody replaced at its address (Parakeet, 25 Dec) can no longer be loaded by anyone who installs this.
node checks\addresses.mjs
if ($LASTEXITCODE -ne 0) { throw 'a download in app\catalog.json is gone or changed (above), so nothing was emptied or built' }
$ErrorActionPreference = 'Stop'; Changelog-Ready CHANGELOG.md $version; Empty-Target $want; $ErrorActionPreference = 'Continue'
$link = Get-Item target -ErrorAction SilentlyContinue
if ($link -and "$($link.Target)" -ne $want) { cmd /c rmdir target | Out-Null; $link = $null }  # rmdir removes only the link
if (-not $link) { New-Item -ItemType Junction target -Target $want -ErrorAction Stop | Out-Null }
$actual = "$((Get-Item target -ErrorAction Stop).Target)"
if ($actual -ne $want) { throw "release target mismatch: target points to '$actual'; expected '$want'" }
$logs = "$env:CARGO_TARGET_DIR/release-logs"
New-Item -ItemType Directory -Force $logs | Out-Null
$commit = "$(git rev-parse HEAD)$(if (git status --porcelain) { ' with changes that are not committed' })"
$setup = "$root\target\x86_64-pc-windows-gnullvm\release\bundle\nsis\Space Command_${version}_x64-setup.exe"
$zip = "$root\target\x86_64-pc-windows-gnullvm\release\bundle\portable\SpaceCommand-portable.zip"
$rows = @()
function Step($name, [scriptblock]$body) {
    $t = Get-Date
    try { $detail = & $body; $ok = $true } catch { $detail = "$_"; $ok = $false }
    $script:rows += [pscustomobject]@{ Step = $name; Result = $(if ($ok) { 'pass' } elseif ($detail -like 'skipped*') { 'skipped' } else { 'FAIL' }); Time = '{0:n0} s' -f ((Get-Date) - $t).TotalSeconds; Detail = "$detail" }
    Write-Host "$(if ($ok) { 'PASS' } else { 'FAIL' })  $name  $detail"
}
# One run of the test room. Its last line is the sum; only exit 0 is a pass (1: a test failed, 2: the room did not work).
function Room($log, [string[]]$a) {
    # To a file, not a pipe: the room's own window would hold a pipe open.
    $p = Start-Process powershell -ArgumentList (@('-NoProfile', '-ExecutionPolicy', 'Bypass', '-File', 'checks\room\room.ps1') + $a) -NoNewWindow -Wait -PassThru -RedirectStandardOutput "$logs/$log" -RedirectStandardError "$logs/$log.err"
    $said = @(Get-Content "$logs/$log" | Where-Object { $_.Trim() }) | Select-Object -Last 1
    if ($p.ExitCode -ne 0) { throw "$said (exit $($p.ExitCode)), see $logs/$log" }
    $said
}

# r36n: the update key pair, made the first time; the private part stays in D:\build\keys.
Step 'update key' { Update-Key 'D:\build\keys' "$root\app\tauri.conf.json" }
# ci first: the packages of the lock file and no others, so a font or library that came in since is really there.
Step 'ui build' { npm --prefix ui ci *> "$logs/ui-build.log"; if ($LASTEXITCODE -eq 0) { npm --prefix ui run build *>> "$logs/ui-build.log" }; if ($LASTEXITCODE -ne 0) { throw "see $logs/ui-build.log" }; 'ui/dist' }
Step 'release build' {
    try { Build-Setup $setup { powershell -NoProfile -ExecutionPolicy Bypass -File app\release.ps1 *>&1 | Out-File -Encoding utf8 "$logs/release.log"; $LASTEXITCODE } | Out-Null }
    catch { throw "$_, see $logs/release.log" }
    '{0:n1} MiB setup' -f ((Get-Item $setup).Length / 1MB)
}
Step 'portable check' {
    $o = powershell -NoProfile -ExecutionPolicy Bypass -File app\portable.ps1 2>&1 | Out-String
    if ($LASTEXITCODE -ne 0) { throw ($o.Trim() -split "`n")[-1] }; ($o.Trim() -split "`n")[-1]
}

if (Packaging-Failed $rows) {  # nothing from a failed packaging step is ever installed or published
    $rows | Format-Table -AutoSize -Wrap | Out-String -Width 220 | Write-Host
    "Stopped: $((Packaging-Failed $rows) -join ', ') did not pass, so nothing is installed. Logs: $logs"
    exit 1
}

# Runs cargo test, logs it, returns pass/fail counts and the failed tests with the target each came from.
function CargoTest($log, [string[]]$a) {
    cmd /c "cargo test --no-fail-fast $a > `"$logs/$log`" 2>&1"
    $code = $LASTEXITCODE
    $out = Get-Content "$logs/$log"
    $r = [pscustomobject]@{ Pass = 0; Fail = 0; Failed = @() }
    $bin = ''; $named = $null
    foreach ($l in $out) {
        if ($l -match '^\s+Running (.+)') { $bin = $Matches[1] }
        if ($l -match '^test result: \w+\. (\d+) passed; (\d+) failed') { $r.Pass += [int]$Matches[1]; $r.Fail += [int]$Matches[2] }
        if ($l -match '^test (\S+) \.\.\. FAILED') { $r.Failed += [pscustomobject]@{ Bin = $bin; Name = $Matches[1] }; $named = $bin }
        # A target that crashed or hung (and was stopped) prints no FAILED line, only this.
        if ($l -match '^error: test failed' -and $named -ne $bin) { $r.Failed += [pscustomobject]@{ Bin = $bin; Name = '(stopped with no result)' } }
    }
    if ($code -ne 0 -and -not $r.Failed) { throw "$($r.Pass) passed, but a test target did not build, see $logs/$log" }
    $r
}

Step 'cargo test, no screen' {
    $r = CargoTest cargo-test.log @('--workspace', '--exclude', 'sc-hands', '--exclude', 'sc-app')
    $app = '-p', 'sc-app', '--bins', '--test', 'headless', '--test', 'ownvoice'  # mcp runs in the room
    $b = CargoTest cargo-test-app.log $app
    $d = "$($r.Pass + $b.Pass) passed, $($r.Fail + $b.Fail) failed"
    # A failure is rerun alone once: the speech round trip can mishear under the full parallel load (seen 19 Dec,
    # Piper "lives in" heard as "libz in"; 3/3 alone). Passing alone is reported, never hidden; failing again is real.
    $alone = @(); $real = @()
    foreach ($x in @($r.Failed | ForEach-Object { ,@('--workspace', '--exclude', 'sc-hands', '--exclude', 'sc-app', $_.Name) }) + @($b.Failed | ForEach-Object { ,@($app + $_.Name) })) {
        $name = $x[-1]; $args2 = $x[0..($x.Count - 2)]
        if ($name -notlike '(*') {
            cmd /c "cargo test $args2 -- --exact $name >> `"$logs/cargo-retry-noscreen.log`" 2>&1"
            if ($LASTEXITCODE -eq 0) { $alone += $name; continue }
        }
        $real += $name
    }
    if ($alone) { $d += "; $($alone.Count) passed alone: $($alone -join ', ')" }
    if ($real) { throw "$d; real: $($real -join ', ')" }; $d
}

Step 'ui tsc' {
    $o = npx --prefix ui tsc -b ui 2>&1 | ForEach-Object { "$_" }
    $n = @($o -match 'error TS').Count
    if ($LASTEXITCODE -ne 0) { throw "$n errors: $(($o -match 'error TS') | Select-Object -First 3)" }; '0 errors'
}
Step 'ui vitest' {
    $j = "$logs/vitest.json"
    Remove-Item $j -ErrorAction SilentlyContinue  # an old green report must never stand in for this run
    Push-Location ui; npx vitest run --reporter=json --outputFile=$j *> "$logs/vitest.log"; $code = $LASTEXITCODE; Pop-Location
    if ($code -ne 0 -or -not (Test-Path $j)) { throw "vitest exit $code, see $logs/vitest.log" }
    $r = Get-Content $j -Raw | ConvertFrom-Json
    $d = "$($r.numPassedTests) passed, $($r.numFailedTests) failed"
    if ($r.numFailedTests -or -not $r.success) { throw $d }; $d
}
# The setup itself, the portable zip and the update from the version before, as on a new PC (it was on this desktop until
# 26 Dec: a check once wrote in the person's own chat).
Step 'installed setup' {
    $old = Get-ChildItem 'D:\build\SpaceCommand-test' -Recurse -Filter *_x64-setup.exe | Where-Object Name -notlike "*_${version}_*" | Sort-Object LastWriteTime | Select-Object -Last 1
    if (-not $old) { throw 'no setup of the version before in D:\build\SpaceCommand-test' }
    Room room-installed.log @('-App', 'installed.mjs', '-Files', "`"$setup|$zip|$($old.FullName)`"")
}
Step 'room, Hands' { Room room-hands.log @() }
Step 'room, app' { Room room-app.log @('-Package', 'sc-app', '-Only', 'mcp') }
Step 'hand over' {
    # Never a build where any step failed or was skipped.
    $bad = @($rows | Where-Object { $_.Result -ne 'pass' } | ForEach-Object { $_.Step })
    if ($bad) { throw "not handed over: $($bad -join ', ') did not pass" }
    Hand-Over 'D:\build\SpaceCommand-test' $setup $zip $version $commit $rows
}

$rows | Format-Table -AutoSize -Wrap | Out-String -Width 220 | Write-Host
"Logs: $logs"
if ($rows | Where-Object { $_.Result -ne 'pass' }) { exit 1 }
