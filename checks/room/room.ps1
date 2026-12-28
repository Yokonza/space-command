# The test room: builds the screen tests of Hands, runs them in our own Windows Sandbox and says what happened.
# Nothing of it touches the owner's windows. Windows PowerShell 5.1, from Git Bash:
#   . /d/build/logs/team.sh hands && powershell -NoProfile -ExecutionPolicy Bypass -File checks/room/room.ps1
#   ... room.ps1 -Only act,edge              only these test programs
#   ... room.ps1 -Only act -Test a_send      and in them only tests with this in their name
#   ... room.ps1 -App setup_undo.mjs         the real app instead, driven by this script of checks\room (-Release: as shipped)
#   ... room.ps1 -App horizon.mjs -Gpu       with this PC's graphics card lent to the room: the live sky needs one
#   ... room.ps1 -App installed.mjs -Files "a|b"   the script gets these finished files (on the drive of the build folder); nothing is built
#   ... room.ps1 -App runtime.mjs -Files "a|b" -Models D:\x\small-ai -Net   with the internet: only for what the app itself must fetch
#   ... room.ps1 -Package sc-app -Only mcp   the test programs of the app that start the app
#   ... room.ps1 -Package sc-voice -Only real -Test 'speaker_speaks --nocapture'   the voice on the room's own speakers
#   ... room.ps1 -Only speed -Test before_and_after -Beside D:\x\speed-old.exe   an older build of the same test, run right after it
# Ends with 0: all passed, 1: a test failed, 2: the room itself did not work (never counted as passed).
# In the room: the built programs and checks\pages, chess (read-only), one empty folder for logs. No network (but with -Net), no
# clipboard, no sound in. Its window stays behind all others; it must not be minimised or closed while tests run.
param([string]$Only = '', [string]$Test = '', [string]$App = '', [string]$Files = '', [string]$Package = 'sc-hands', [switch]$Release, [switch]$Gpu, [switch]$Net, [string]$Models = '', [string]$Beside = '', [int]$Minutes = 90, [int]$Memory = 6144, [string]$Out = "D:\build\logs\room\$(Get-Date -Format 'dd-HHmmss')")
$ErrorActionPreference = 'Stop'
$root = (Resolve-Path "$PSScriptRoot\..\..").Path
$free = [math]::Floor((Get-PSDrive C).Free / 1GB)
if ($free -lt 12) { "C: has only $free GB free and the room needs about 3 of it, so it does not start (limit 12)"; exit 2 }

Add-Type -TypeDefinition @'
using System;
using System.Diagnostics;
using System.Runtime.InteropServices;
public static class Room {
    [StructLayout(LayoutKind.Sequential)] struct Rect { public int L, T, R, B; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowEx(IntPtr parent, IntPtr after, string cls, string title);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] static extern bool IsIconic(IntPtr w);
    [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr w, int how);
    [DllImport("user32.dll")] static extern bool EnableWindow(IntPtr w, bool on);
    [DllImport("user32.dll")] static extern bool SetWindowPos(IntPtr w, IntPtr after, int x, int y, int cx, int cy, uint flags);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, out Rect r);
    [DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")] static extern bool AttachThreadInput(uint a, uint b, bool on);
    [DllImport("user32.dll")] static extern bool SetProcessDPIAware();
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    static Room() { SetProcessDPIAware(); }

    // The room's window: by its program and class, never by a title.
    public static IntPtr Window() {
        IntPtr w = IntPtr.Zero;
        while ((w = FindWindowEx(IntPtr.Zero, w, "WinUIDesktopWin32WindowClass", null)) != IntPtr.Zero) {
            uint pid;
            GetWindowThreadProcessId(w, out pid);
            try { if (IsWindowVisible(w) && Process.GetProcessById((int)pid).ProcessName == "WindowsSandboxRemoteSession") return w; }
            catch (ArgumentException) { }
        }
        return IntPtr.Zero;
    }

    // Behind all others, never minimised (real keys and pictures stop then). `had`: gets the focus back if the room took it.
    public static void Park(IntPtr w, IntPtr had) {
        if (IsIconic(w)) ShowWindow(w, 4);
        SetWindowPos(w, new IntPtr(1), 0, 0, 0, 0, 0x0213);
        // This PC's pointer may rest on the room's picture: then each pointer move of a test came back in as a person's.
        EnableWindow(FindWindowEx(w, IntPtr.Zero, "AtlAxWin", null), false);
        if (GetForegroundWindow() != w || had == IntPtr.Zero || had == w) return;
        uint pid, me = GetCurrentThreadId(), his = GetWindowThreadProcessId(w, out pid);
        bool on = AttachThreadInput(me, his, true);
        SetForegroundWindow(had);
        if (on) AttachThreadInput(me, his, false);
    }

    // The room's screen is as big as the inside of its window.
    public static void Grow(IntPtr w, int dx, int dy) {
        Rect r;
        if (GetWindowRect(w, out r)) SetWindowPos(w, IntPtr.Zero, 0, 0, r.R - r.L + dx, r.B - r.T + dy, 0x0214);
    }
}
'@

function Wsb([string]$a, [int]$seconds = 60) {
    $psi = New-Object System.Diagnostics.ProcessStartInfo (Get-Command wsb.exe).Source, "$a --raw"
    $psi.UseShellExecute = $false; $psi.CreateNoWindow = $true; $psi.RedirectStandardOutput = $true; $psi.RedirectStandardError = $true
    $p = [System.Diagnostics.Process]::Start($psi)
    if (-not $p.WaitForExit($seconds * 1000)) { $p.Kill(); $script:said = "no answer in $seconds s"; return }
    $script:said = $p.StandardError.ReadToEnd().Trim()
    $text = $p.StandardOutput.ReadToEnd().Trim()
    if ($p.ExitCode -eq 0 -and $text) { $text | ConvertFrom-Json }
}
function Running {
    $r = Wsb 'list'
    if (-not $r) { throw "wsb list failed: $script:said" }
    @($r.WindowsSandboxEnvironments | ForEach-Object { $_.Id } | Where-Object { $_ })
}
Add-Type -AssemblyName Microsoft.VisualBasic
$pc = New-Object Microsoft.VisualBasic.Devices.ComputerInfo
function Until([string]$what, [int]$seconds, [scriptblock]$ok) {
    $end = (Get-Date).AddSeconds($seconds)
    while (-not (& $ok)) {
        # With the graphics card lent out this PC goes first: too little memory left ends the run, and only this room.
        if ($Gpu -and $pc.AvailablePhysicalMemory -lt 2GB) { throw "this PC has only $([math]::Round($pc.AvailablePhysicalMemory / 1GB, 1)) GB of memory left" }
        if ((Get-Date) -gt $end) { throw "waited $seconds s for $what. wsb said: $script:said" }
        Start-Sleep -Milliseconds 100
    }
}

$id = $null; $code = 2; $stage = $null
try {
    # Built outside, by cargo, which says as JSON which programs it made.
    Push-Location $root
    try {
        if ($Files) { $made = @() }
        elseif ($App) {
            npm --prefix ui run build | Out-Null
            if ($LASTEXITCODE -ne 0) { throw 'the interface did not build' }
            $made = cargo build -j 2 -p sc-app -p sc-hands --bins --message-format=json @(if ($Release) { '--release' })
            if ($LASTEXITCODE -ne 0) { throw 'the app did not build' }
        } else {
            $what = if ($Only) { $Only -split ',' | ForEach-Object { if ($_ -eq 'lib') { '--lib' } else { '--test', $_ } } } else { '--lib', '--tests' }
            $made = cargo test --no-run -j 2 -p $Package --message-format=json @what
            if ($LASTEXITCODE -ne 0) { throw 'the tests did not build' }
            # The one example a test starts, as the plain program it is.
            $made += cargo build -j 2 -p sc-hands --message-format=json --example exit_trapped
            if ($LASTEXITCODE -ne 0) { throw 'the example did not build' }
            if ($Package -eq 'sc-app') {
                $made += cargo build -j 2 -p sc-app -p sc-hands --bins --message-format=json
                if ($LASTEXITCODE -ne 0) { throw 'the app did not build' }
            }
        }
    } finally { Pop-Location }
    $made = @($made | Where-Object { $_ -like '{*"compiler-artifact"*' } | ForEach-Object { $_ | ConvertFrom-Json } | Where-Object { $_.executable })
    $tests = @($made | Where-Object { $_.profile.test -and "$($_.target.kind)" -ne 'bin' })
    $programs = @($made | Where-Object { -not $_.profile.test })
    $target = (Resolve-Path $env:CARGO_TARGET_DIR).Path.TrimEnd('\')
    $exe = ($programs | Where-Object { $_.target.name -in 'space-command', 'sc-voice-cli' } | Select-Object -Last 1).executable
    if ($exe) { $programs += @(Get-ChildItem (Split-Path $exe) -Filter *.dll | ForEach-Object { @{ executable = $_.FullName } }) }
    if ($App) {
        # The room has no Node: ours runs the script, which prints its results as cargo does.
        $give = if ($Files) { $Files -split '\|' | ForEach-Object { (Resolve-Path -LiteralPath $_).Path } } else { [IO.Path]::GetFullPath($exe) }
        if ($Files) { $programs = @($give | ForEach-Object { @{ executable = $_ } }) }
        Copy-Item (Get-Command node.exe).Source "$target\node.exe" -Force
        $tests = @(@{ target = @{ name = [IO.Path]::GetFileNameWithoutExtension($App) }; executable = "$target\node.exe"; first = "`"$root\checks\room\$App`" `"$($give -join '" "')`"" })
    } elseif ($tests | Where-Object { $_.target.name -eq 'chess' }) {
        # The other player of the chess game.
        Copy-Item (Get-Command node.exe).Source "$target\node.exe" -Force
        $programs += @{ executable = "$target\node.exe" }
    }
    foreach ($b in $Beside -split "\|" | Where-Object { $_ }) { $tests += @{ target = @{ name = [IO.Path]::GetFileNameWithoutExtension($b) }; executable = (Resolve-Path -LiteralPath $b).Path } }
    if (-not $tests -or -not $programs) { throw 'cargo named no test programs' }

    # Links to them and nothing else, so the room never sees the rest of the drive.
    $stage = "$target-room"
    if (Test-Path $stage) { Remove-Item $stage -Recurse -Force }
    foreach ($m in $tests + $programs) {
        $to = "$stage\" + [IO.Path]::GetFullPath($m.executable).Substring(3)
        if (Test-Path -LiteralPath $to) { continue }  # cargo names a program again in its next build
        New-Item -ItemType Directory -Force (Split-Path $to) | Out-Null
        New-Item -ItemType HardLink -Path $to -Target $m.executable | Out-Null
    }
    New-Item -ItemType Directory -Force "$Out\in", "$Out\out" | Out-Null
    Copy-Item "$PSScriptRoot\guest.ps1", "$PSScriptRoot\cannot.txt" "$Out\in"
    New-Item -ItemType Directory "$Out\in\checks" | Out-Null
    Copy-Item "$root\checks\pages", "$root\checks\chess", "$root\checks\room" "$Out\in\checks" -Recurse
    @{
        drive = $target.Substring(0, 2); source = $root; test = $Test; programs = @($programs | ForEach-Object { [IO.Path]::GetFullPath($_.executable) } | Select-Object -Unique)
        jobs = @($tests | ForEach-Object { @{ name = $_.target.name; exe = [IO.Path]::GetFullPath($_.executable); first = "$($_.first)" } })
    } | ConvertTo-Json -Depth 5 | Set-Content "$Out\in\list.json" -Encoding UTF8

    # What the room takes and the 2 GB this PC keeps must both be free now, after the build, or it would be ended half way.
    $end = (Get-Date).AddMinutes(30)
    while ($pc.AvailablePhysicalMemory -lt $Memory * 1MB + 2GB) {
        if ((Get-Date) -gt $end) { throw "no room for the room: $([math]::Round($pc.AvailablePhysicalMemory / 1GB, 1)) GB free for 30 minutes, it needs $($Memory / 1024 + 2)" }
        Start-Sleep -Seconds 5
    }
    if (@(Running).Count) { throw 'a sandbox is open already; it may be the owner''s, so it is left alone' }
    $map = { param($from, $to, $ro) "<MappedFolder><HostFolder>$from</HostFolder><SandboxFolder>$to</SandboxFolder><ReadOnly>$ro</ReadOnly></MappedFolder>" }
    # The room has no WebView2, so the app gets this PC's, read-only. Nothing is installed.
    $web = if ($App -or $Package -eq 'sc-app') {
        $v = Get-ChildItem "${env:ProgramFiles(x86)}\Microsoft\EdgeWebView\Application" -Directory | Where-Object { Test-Path "$($_.FullName)\msedgewebview2.exe" } | Sort-Object { [version]$_.Name } | Select-Object -Last 1
        if (-not $v) { throw 'this PC has no WebView2 to lend' }
        & $map $v.FullName 'C:\room\webview' 'true'
    }
    if ($Models) { $web = "$web" + (& $map (Resolve-Path -LiteralPath $Models).Path 'C:\room\models' 'true') } # voice models lent read-only
    $xml = "<Configuration><vGPU>$(if ($Gpu) { 'Enable' } else { 'Disable' })</vGPU>" +
        "<Networking>$(if ($Net) { 'Enable' } else { 'Disable' })</Networking>" + '<AudioInput>Disable</AudioInput><VideoInput>Disable</VideoInput>' +
        '<PrinterRedirection>Disable</PrinterRedirection><ClipboardRedirection>Disable</ClipboardRedirection><MemoryInMB>' + $Memory + '</MemoryInMB><MappedFolders>' +
        (& $map "$Out\in" 'C:\room\in' 'true') + (& $map $stage 'C:\room\built' 'true') + (& $map "$Out\out" 'C:\room\out' 'false') + $web +
        '</MappedFolders><LogonCommand><Command>powershell.exe -NoProfile -ExecutionPolicy Bypass -WindowStyle Hidden -File C:\room\in\guest.ps1</Command></LogonCommand></Configuration>'
    $id = [guid]::NewGuid().ToString()
    $began = Get-Date
    [void](Wsb "start --id $id --config `"$xml`"" 240)
    Until 'the room to be listed' 60 { (Running) -contains $id }

    $had = [Room]::GetForegroundWindow()
    [void](Start-Process (Get-Command wsb.exe).Source "connect --id $id" -WindowStyle Hidden -PassThru)
    Until 'the room''s window' 90 { [Room]::Window() -ne [IntPtr]::Zero }
    $w = [Room]::Window()
    [Room]::Park($w, $had)
    # The room writes how big its screen is until it is about 1920x1080, then it starts.
    $size = "$Out\out\size.txt"; $last = ''
    Until 'the room to start its tests' 240 {
        [Room]::Park($w, $had)
        $s = if (Test-Path $size) { "$(Get-Content $size -ErrorAction SilentlyContinue)" }
        if ($s -match '^(\d+)x(\d+) ' -and $s -ne $last) { $last = $s; [Room]::Grow($w, 1920 - [int]$Matches[1], 1080 - [int]$Matches[2]) }
        Test-Path "$Out\out\results.json"
    }
    "the room runs since $([int]((Get-Date) - $began).TotalSeconds) s; logs: $Out\out"
    $res = $null
    Until 'the tests to end' ($Minutes * 60) {
        if ([Room]::Window() -eq [IntPtr]::Zero) { throw 'the room''s window was closed' }
        try { $script:res = Get-Content -Raw "$Out\out\results.json" -ErrorAction Stop | ConvertFrom-Json } catch { }
        $script:res.finished -or $script:res.error
    }
    if (-not $res.finished) { throw "stopped before the end: $($res.error)" }
    $res.jobs | Select-Object name, passed, failed, @{n = 'passed alone'; e = { $_.alone -join ', ' } }, @{n = 'REAL FAILURES'; e = { $_.real -join ', ' } }, seconds, problem |
        Format-Table -AutoSize -Wrap | Out-String -Width 200 | Write-Host
    "cannot run in the room, so not counted:"
    Get-Content "$PSScriptRoot\cannot.txt" | Where-Object { $_ -and $_ -notlike '#*' } | ForEach-Object { "  $_" }
    $sum = { param($p) ($res.jobs | Measure-Object $p -Sum).Sum }
    $alone = @($res.jobs | ForEach-Object { $_.alone }).Count; $real = @($res.jobs | ForEach-Object { $_.real }).Count
    $bad = @($res.jobs | Where-Object { $_.problem }).Count
    "$(& $sum 'passed') passed, $alone passed only alone, $real failed, $bad programs with a problem. Windows $($res.windows), screen $($res.screen), Edge $($res.edge), $([int]((Get-Date) - $began).TotalMinutes) min"
    $code = [int][bool]($real + $bad)
}
catch { Write-Host "ROOM: $($_.Exception.Message)" }
finally {
    if ($id -and ((Running) -contains $id)) { [void](Wsb "stop --id $id" 120) }
    if ($stage -and (Test-Path $stage)) { Remove-Item $stage -Recurse -Force -ErrorAction SilentlyContinue }
}
exit $code
