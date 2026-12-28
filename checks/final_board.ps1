# Final scoreboard on a release folder: normal and --vary, Haiku and qwen3.5:4b, 2 runs per task each.
# powershell -File checks/final_board.ps1 [-Exe <folder with the exe files>] [-Runs 2] [-Only 1,5] [-Brains a,b] [-Modes normal,vary] [-Doc docs/BENCHMARK.md]
# It closes only processes its own runs started (PID and start time from scoreboard.py's ledger), never by name.
# Each run takes the screen turn itself (scoreboard.py waits for the acting lock and the app holds it while it acts).
# It is NOT wrapped in `agents.py --turn`: that would hold the same lock for the whole board, so the app under test
# could never take it and every run would wait 600 s and count as not run.
param(
    [string]$Exe = 'E:\sc-c4-target\x86_64-pc-windows-gnullvm\release',  # what checks/release.ps1 builds
    [int]$Runs = 2,
    [string]$Only = '',
    [string[]]$Brains = @('claude-code:haiku', 'ollama:qwen3.5:4b'),
    [string[]]$Modes = @('normal', 'vary'),
    [string]$Doc = "$PSScriptRoot\..\docs\BENCHMARK.md"
)
$ErrorActionPreference = 'Stop'
$root = Resolve-Path "$PSScriptRoot\.."
foreach ($n in 'space-command.exe', 'sc-hands.exe', 'testwin.exe') { if (-not (Test-Path "$Exe\$n")) { throw "no $n in $Exe" } }
. "$PSScriptRoot\script_lib.ps1"
$env:SC_BOARD_PIDS = Join-Path ([IO.Path]::GetTempPath()) "sc-board-pids-$PID.txt"
$tasks = if ($Only) { [int[]]($Only -split ',') } else { 1..22 }
$incomplete = @()

function Ensure-Ollama {
    $has = { try { (Invoke-RestMethod -TimeoutSec 3 http://127.0.0.1:11500/api/tags).models.name -contains 'qwen3.5:4b' } catch { $false } }
    if (& $has) { return 'test Ollama on 11500 has qwen3.5:4b' }
    $env:OLLAMA_MODELS = 'D:\build\models\ollama'; $env:OLLAMA_HOST = '127.0.0.1:11500'; $env:OLLAMA_VULKAN = '1'
    Start-Process -WindowStyle Hidden ollama serve
    foreach ($i in 1..30) { Start-Sleep 1; if (& $has) { return 'started test Ollama on 11500, qwen3.5:4b there' } }
    throw 'test Ollama on 11500 has no qwen3.5:4b (pull it into D:\build\models\ollama)'
}

function Median($v) {
    $s = @($v | Sort-Object); if (-not $s) { return '-' }
    $m = if ($s.Count % 2) { $s[($s.Count - 1) / 2] } else { ($s[$s.Count / 2 - 1] + $s[$s.Count / 2]) / 2 }
    '{0:n1}' -f ($m / 1000)
}

[Console]::OutputEncoding = [Text.Encoding]::UTF8
Ensure-Ollama
$keep = Join-Path ([IO.Path]::GetTempPath()) 'sc-scoreboard-logs'
$rows = @(); $wrongs = @()
foreach ($mode in $Modes) {
    $a = @('-I', "$root\checks\scoreboard.py", $Exe, $Runs) + $Brains
    if ($mode -eq 'vary') { $a += '--vary' }
    if ($Only) { $a += '--only', $Only }
    $log = Join-Path ([IO.Path]::GetTempPath()) "sc-final-board-$mode-$PID.log"
    & python @a | Tee-Object -FilePath $log | Write-Host
    $code = $LASTEXITCODE
    Close-Ours $env:SC_BOARD_PIDS | Write-Host
    if ($code -ne 0) { $incomplete += "$mode`: scoreboard.py exit $code" }
    $session = (Get-Content $log | Where-Object { $_ -like 'Runs: *' } | Select-Object -First 1) -replace '^Runs: .*\\(.+)-\*$', '$1'
    if (-not $session) { throw "scoreboard printed no Runs line, see $log" }
    $all = Get-ChildItem $keep -Directory -Filter "$session-*" | Where-Object { Test-Path "$($_.FullName)\run.json" } | ForEach-Object { Get-Content "$($_.FullName)\run.json" -Raw | ConvertFrom-Json | Add-Member -PassThru folder $_.FullName }
    $incomplete += Board-Missing $all $Brains $tasks $Runs | ForEach-Object { "$mode`: no result for $_" }
    foreach ($b in $Brains) {
        $rs = @($all | Where-Object { $_.model -eq $b })
        $done = @($rs | Where-Object { $_.outcome.PSObject.Properties['ok'] })  # the rest the setup broke or skipped: not right
        $w = @($done | Where-Object { $_.outcome.wrong })
        $rows += [pscustomobject]@{ Brain = $b; Mode = $mode; Right = "$(@($done | Where-Object { $_.outcome.ok }).Count)/$($rs.Count)"
            'Wrong claims' = $w.Count; 'Stopped unsure' = @($done | Where-Object { -not $_.outcome.claimed -and -not $_.outcome.ok }).Count
            'Not run' = $rs.Count - $done.Count; 'Median s' = Median ($done | ForEach-Object { $_.outcome.end } | Where-Object { $null -ne $_ }) }
        $wrongs += $w | ForEach-Object { "- $b, $mode, task $($_.task) run $($_.run): `"$($_.words)`". Said: `"$(($_.outcome.reply -replace '\s+', ' ').Substring(0, [Math]::Min(120, $_.outcome.reply.Length)))`". Log: $($_.folder)" }
    }
}
Remove-Item $env:SC_BOARD_PIDS -ErrorAction SilentlyContinue

$setup = Get-ChildItem "$Exe\bundle\nsis\*-setup.exe" -ErrorAction SilentlyContinue | Sort-Object LastWriteTime | Select-Object -Last 1
$sha = if ($setup) { (Get-FileHash $setup.FullName).Hash.Substring(0, 12) } else { 'no setup, space-command.exe ' + (Get-FileHash "$Exe\space-command.exe").Hash.Substring(0, 12) }
$md = @("", "## Final board ($(Get-Date -Format 'd MMMM yyyy'), $sha)", "",
    "Folder $Exe, $Runs run(s) per task, tasks: $(if ($Only) { $Only } else { 'all 22' }). Right is read from the window, never from the AI. Stopped unsure: ended without claiming done and not right. Not run: the setup broke (counted as not right). Median s: time to the app's last event.", "",
    '| Brain | Mode | Right | Wrong claims | Stopped unsure | Not run | Median s |', '|---|---|---|---|---|---|---|')
$md += $rows | ForEach-Object { "| $($_.Brain) | $($_.Mode) | $($_.Right) | $($_.'Wrong claims') | $($_.'Stopped unsure') | $($_.'Not run') | $($_.'Median s') |" }
# An incomplete board never says "Wrong claims: none.": the missing runs could hold some.
if ($incomplete) { $md += '', "Board incomplete, $(@($incomplete).Count) problem(s):"; $md += $incomplete | ForEach-Object { "- $_" } }
$md += '', $(if ($wrongs) { 'Wrong claims:' } elseif ($incomplete) { 'Wrong claims in the runs that finished: none.' } else { 'Wrong claims: none.' })
$md += $wrongs
Add-Content -Encoding utf8 $Doc $md
$md | Write-Host
"Written to $Doc"
if ($incomplete) { exit 1 }
