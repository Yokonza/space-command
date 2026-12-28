# Unit tests for checks/script_lib.ps1, fakes only: powershell -NoProfile -File checks/test_script_lib.ps1
$ErrorActionPreference = 'Stop'
. "$PSScriptRoot\script_lib.ps1"
$fails = 0
function Check($name, $ok) { if ($ok) { "ok    $name" } else { "FAIL  $name"; $script:fails++ } }
$tmp = Join-Path ([IO.Path]::GetTempPath()) "sc-test-script-lib-$PID"
New-Item -ItemType Directory -Force $tmp | Out-Null

# Close-Ours: only ledger entries whose PID and start time both match; never by name.
$t0 = [datetime]'2026-12-19T01:00:00'
$procs = @(
    [pscustomobject]@{ Id = 11; Name = 'testwin.exe'; StartTime = $t0 }                       # ours
    [pscustomobject]@{ Id = 12; Name = 'space-command.exe'; StartTime = $t0.AddSeconds(5) }   # PID reused by another
    [pscustomobject]@{ Id = 13; Name = 'space-command.exe'; StartTime = $t0 }                 # portable copy elsewhere
    [pscustomobject]@{ Id = 14; Name = 'testwin.exe'; StartTime = $t0 }                       # another AI's testwin
)
$ledger = "$tmp\pids.txt"
"11 $($t0.ToFileTimeUtc())", "12 $($t0.ToFileTimeUtc())", "99 $($t0.ToFileTimeUtc())" | Set-Content $ledger
$killed = @(); Close-Ours $ledger $procs { param($id) $script:killed += $id } | Out-Null
Check 'Close-Ours kills only ours (PID and start time)' ("$killed" -eq '11')
$killed = @(); Close-Ours "$tmp\none.txt" $procs { param($id) $script:killed += $id } | Out-Null
Check 'Close-Ours with no ledger kills nothing' ($killed.Count -eq 0)

# scoreboard.py's ledger line matches what Close-Ours reads from a live process (this shell; the killer is a fake).
$env:SC_BOARD_PIDS = "$tmp\live.txt"
py -3.14 -I -c "import sys; sys.path.insert(0, sys.argv[1]); import scoreboard; scoreboard.ledger(int(sys.argv[2]))" $PSScriptRoot $PID
$env:SC_BOARD_PIDS = $null
$killed = @(); Close-Ours "$tmp\live.txt" -Kill { param($id) $script:killed += $id } | Out-Null
Check 'scoreboard.ledger + Close-Ours agree on a live process' ("$killed" -eq "$PID")

# Board-Missing: every brain x task x run must have a record.
$recs = @(foreach ($b in 'a', 'b') { foreach ($t in 1, 2) { foreach ($r in 0, 1) { [pscustomobject]@{ model = $b; task = $t; run = $r } } } })
Check 'Board-Missing: full board has none' (@(Board-Missing $recs @('a', 'b') @(1, 2) 2).Count -eq 0)
$m = @(Board-Missing ($recs | Where-Object { -not ($_.model -eq 'b' -and $_.task -eq 2 -and $_.run -eq 1) }) @('a', 'b') @(1, 2) 2)
Check 'Board-Missing names the one missing run' ("$m" -eq 'b task 2 run 1')
Check 'Board-Missing: a brain with no records at all' (@(Board-Missing @() @('a') @(1) 1).Count -eq 1)

# Build-Setup: a failing build fails even when an old installer is still there.
$setup = "$tmp\setup.exe"
'old' | Set-Content $setup
$err = $null; try { Build-Setup $setup { 1 } | Out-Null } catch { $err = "$_" }
Check 'Build-Setup: non-zero exit fails though an old setup exists' ($null -ne $err)
'old' | Set-Content $setup
$err = $null; try { Build-Setup $setup { 0 } | Out-Null } catch { $err = "$_" }
Check 'Build-Setup: exit 0 but no new setup fails (old one deleted first)' ($null -ne $err)
$err = $null; try { Build-Setup $setup { 'new' | Set-Content $setup; 0 } | Out-Null } catch { $err = "$_" }
Check 'Build-Setup: exit 0 and a new setup passes' ($null -eq $err)

# Packaging-Failed: a packaging step that failed, even with a setup on disk, stops the run before the install.
$rows = @([pscustomobject]@{ Step = 'ui build'; Result = 'pass' }, [pscustomobject]@{ Step = 'release build'; Result = 'FAIL' },
    [pscustomobject]@{ Step = 'cargo test, no screen'; Result = 'FAIL' })
Check 'Packaging-Failed names the failed packaging step' ("$(Packaging-Failed $rows)" -eq 'release build')
$rows[1].Result = 'pass'
Check 'Packaging-Failed: none when packaging passed' (@(Packaging-Failed $rows).Count -eq 0)
$r = Get-Content "$PSScriptRoot\release.ps1" -Raw
Check 'release.ps1 asks for free space before it empties the build folder' ($r.IndexOf('Get-PSDrive') -gt 0 -and $r.IndexOf('Get-PSDrive') -lt $r.IndexOf('Empty-Target $want'))
Check 'release.ps1 stops on Packaging-Failed before the installed stage' ($r.IndexOf('if (Packaging-Failed $rows)') -gt 0 -and $r.IndexOf('if (Packaging-Failed $rows)') -lt $r.IndexOf("Step 'installed setup'"))

# 23 Dec: nothing of a release opens our app, a setup or a test window on the person's desktop.
$steps = $r + (Get-Content "$PSScriptRoot\..\app\release.ps1", "$PSScriptRoot\..\app\portable.ps1" -Raw)
Check 'app\release.ps1 hides no step''s own message (0.0.4 stopped with no reason in the log)' ((Get-Content "$PSScriptRoot\..\app\release.ps1" -Raw) -notmatch '2>\s*\$null')
Check 'A release starts no app, setup or test window here: only the room does' ($steps -notmatch 'agents\.py|installed\.py|installer_safe|&\s*"\$(setup|try|rel|pack)')
Check 'A release needs the room for the setup, Hands and the app' (@("'-App', 'installed.mjs'", 'room-hands.log', "'-Package', 'sc-app', '-Only', 'mcp'" | Where-Object { -not $r.Contains($_) }).Count -eq 0)

# SC-17, SC-32: the licences ship, and npm gives one exact version.
$ships = @((Get-Content "$PSScriptRoot\..\app\tauri.release.json" -Raw | ConvertFrom-Json).bundle.resources.PSObject.Properties)
Check 'The setup and the portable zip carry the licence and the third-party notices' (@($ships | Where-Object { $_.Value -in 'LICENSE.txt', 'THIRD-PARTY.md', 'THIRD-PARTY-LICENSES.txt' -and (Test-Path "$PSScriptRoot\..\app\$($_.Name)") }).Count -eq 3)
$npx = @("$PSScriptRoot\script_lib.ps1", "$PSScriptRoot\..\app\release.ps1" | ForEach-Object { [regex]::Matches((Get-Content $_ -Raw), '@tauri-apps/cli@(\S+)') } | ForEach-Object { $_.Groups[1].Value })
Check 'The Tauri tool is pinned to one exact version' ($npx.Count -eq 2 -and -not ($npx -ne '$TauriCli') -and $TauriCli -match '^\d+\.\d+\.\d+$')

# Empty-Target: the tag is there when cargo cleans, and anything left behind stops the release.
$tgt = "$tmp\target"; New-Item -ItemType Directory "$tgt\release-logs" | Out-Null; 'old' | Set-Content "$tgt\old.rlib"
$err = $null; try { Empty-Target $tgt { 'cannot clean' } } catch { $err = "$_" }
Check 'Empty-Target: a folder that stays full stops with what is left' ($err -like '*not empty*old.rlib*cannot clean*')
$tagged = $false
Empty-Target $tgt { $script:tagged = Test-Path "$tgt\CACHEDIR.TAG"; Remove-Item $tgt -Recurse -Force }
Check 'Empty-Target: tag before cleaning, then only the tag' ($tagged -and "$((Get-ChildItem $tgt -Force).Name)" -eq 'CACHEDIR.TAG')
'old' | Set-Content "$tgt\old.rlib"
$env:CARGO_TARGET_DIR, $was = $tgt, $env:CARGO_TARGET_DIR; Push-Location "$PSScriptRoot\.."; Empty-Target $tgt; Pop-Location; $env:CARGO_TARGET_DIR = $was
Check 'Empty-Target: real cargo clean empties it' ("$((Get-ChildItem $tgt -Force).Name)" -eq 'CACHEDIR.TAG')

# Update-Key: made once (a fake generator here, never the owner's D:\build\keys), public part into the config only.
$conf = "$tmp\tauri.conf.json"
'{ "plugins": { "updater": { "pubkey": "" } } }' | Set-Content $conf
$gen = 0; $fake = { param($k) $script:gen++; 'SECRET' | Set-Content $k; 'UFVCTElD' | Set-Content "$k.pub" }
$said = Update-Key "$tmp\keys" $conf $fake
Check 'Update-Key makes a pair the first time' ($gen -eq 1 -and $said -like 'new key pair made*')
Check 'Update-Key puts only the public part in the config' ((Get-Content $conf -Raw) -match '"pubkey": "UFVCTElD"' -and (Get-Content $conf -Raw) -notmatch 'SECRET')
Check 'Update-Key keeps an existing key' ((Update-Key "$tmp\keys" $conf $fake) -like 'key found*' -and $gen -eq 1)
Check 'Update-Key never prints the private part' ("$(Update-Key "$tmp\keys" $conf $fake)" -notmatch 'SECRET')

# Changelog-Ready: the version has its own part and no draft marks in it; marks in another part do not count.
function Said($text) { [IO.File]::WriteAllText("$tmp\notes.md", $text); try { Changelog-Ready "$tmp\notes.md" '0.0.4'; 'ready' } catch { "$_" } }
Check 'Changelog-Ready: a finished part passes' ((Said "# Changelog`r`n`r`n## 0.0.4`r`n- Done.`r`n`r`n## 0.0.3`r`n- [CHECK]`r`n") -eq 'ready')
Check 'Changelog-Ready: no part of its own stops' ((Said "# Changelog`n`n## 0.0.3`n- Done, not 0.0.4.`n") -like '*no part*')
Check 'Changelog-Ready: [CHECK] stops' ((Said "## 0.0.4`n- Seen: [CHECK]`n`n## 0.0.3`n") -like "*still holds*CHECK*")
Check 'Changelog-Ready: [NUMBERS stops, also in the last part' ((Said "## 0.0.4`r`n- Of 100: [NUMBERS: right / no]") -like "*still holds*NUMBERS*")
Check 'release.ps1 asks for every download before it empties the build folder' ($r.IndexOf('node checks\addresses.mjs') -gt 0 -and $r.IndexOf('node checks\addresses.mjs') -lt $r.IndexOf('Empty-Target $want'))
Check 'release.ps1 looks at the changelog before it empties the build folder' ($r -match 'Changelog-Ready CHANGELOG\.md \$version; Empty-Target \$want')

# Update-Manifest: none without a signature; with one, a latest.json the updater reads.
$setup = "$tmp\Space Command_0.0.2_x64-setup.exe"
'x' | Set-Content $setup
"- One. Two.", "text", "- Three.", "- Four.", "- Five." | Set-Content "$tmp\CHANGELOG.md"
Check 'Update-Manifest: no .sig, no files' ((Update-Manifest $setup '0.0.2' 'https://example.org/sc/latest.json' "$tmp\CHANGELOG.md") -like 'no update files*' -and -not (Test-Path "$tmp\latest.json"))
'U0lH' | Set-Content "$setup.sig"
$said = Update-Manifest $setup '0.0.2' 'https://updates.space-command.invalid/latest.json' "$tmp\CHANGELOG.md"
$m = Get-Content "$tmp\latest.json" -Raw | ConvertFrom-Json
Check 'Update-Manifest: version, signature, address and three short notes' ($m.version -eq '0.0.2' -and $m.platforms.'windows-x86_64'.signature -eq 'U0lH' -and $m.platforms.'windows-x86_64'.url -eq 'https://updates.space-command.invalid/Space.Command_0.0.2_x64-setup.exe' -and $m.notes -eq "- One.`n- Three.`n- Four.")
Check 'Update-Manifest: says when the address is not set yet' ($said -like '*not set yet*')
# r35u: app\release.ps1 gives a path relative to its own place; .NET alone read it from the process's folder.
Remove-Item "$tmp\latest.json"
Push-Location $tmp; $null = Update-Manifest '.\Space Command_0.0.2_x64-setup.exe' '0.0.2' 'https://example.org/sc/latest.json' "$tmp\CHANGELOG.md" 2>$null; Pop-Location
Check 'Update-Manifest: a path relative to where the script stands' (Test-Path "$tmp\latest.json")

# Hand-Over: the version before stays whole in its own folder, and nothing kept there is replaced.
$dir = "$tmp\for owner"; New-Item -ItemType Directory $dir | Out-Null
$new = "$tmp\Space Command_0.0.4_x64-setup.exe"; $zip = "$tmp\SpaceCommand-portable.zip"; 'new setup' | Set-Content $new; 'new zip' | Set-Content $zip
foreach ($f in 'Space Command_0.0.3_x64-setup.exe', 'SpaceCommand-portable.zip', 'BUILD.txt', 'RELEASE-NOTES.md') { "old $f" | Set-Content "$dir\$f" }
$pass = @([pscustomobject]@{ Step = 'ui build'; Result = 'pass'; Detail = 'x' })
function Hand { try { Hand-Over $dir $new $zip '0.0.4' 'abc123' $pass } catch { "ERR $_" } }
$null = Hand
$kept = @(Get-ChildItem "$dir\old-0.0.3" | Where-Object { (Get-Content $_.FullName) -eq "old $($_.Name)" })
$b = Get-Content "$dir\BUILD.txt" -Raw
Check 'Hand-Over: all four files of 0.0.3 are kept as they were' ($kept.Count -eq 4 -and -not (Test-Path "$dir\Space Command_0.0.3_x64-setup.exe"))
Check 'Hand-Over: BUILD.txt has the commit, the date and both hashes' ($b -match 'Commit abc123' -and $b -match (Get-Date -Format 'yyyy-MM-dd') -and $b -match (Get-FileHash $new).Hash -and $b -match (Get-FileHash $zip).Hash)
$null = Hand
Check 'Hand-Over: a second run of 0.0.4 leaves old-0.0.3 alone' (@(Get-ChildItem "$dir\old-0.0.3").Count -eq 4 -and (Get-Content "$dir\old-0.0.3\BUILD.txt") -eq 'old BUILD.txt' -and -not (Test-Path "$dir\old-0.0.4"))
'another' | Set-Content "$dir\Space Command_0.0.3_x64-setup.exe"
Check 'Hand-Over: a file that is kept already stops it before anything moves' ((Hand) -like 'ERR *already has*' -and (Get-Content "$dir\old-0.0.3\BUILD.txt") -eq 'old BUILD.txt' -and (Test-Path "$dir\BUILD.txt"))
Remove-Item "$dir\Space Command_0.0.4_x64-setup.exe", "$dir\old-0.0.3\Space Command_0.0.3_x64-setup.exe", "$dir\old-0.0.3\BUILD.txt", "$dir\old-0.0.3\SpaceCommand-portable.zip"
Check 'Hand-Over: a move that was cut off goes on' ((Hand) -like '0.0.4 is in*' -and @(Get-ChildItem "$dir\old-0.0.3").Count -eq 4)
Check 'release.ps1 leaves the website alone' ($r -notmatch 'site[\\/](downloads|src|build)')

Remove-Item $tmp -Recurse -Force
if ($fails) { "$fails failed"; exit 1 } else { 'all passed' }
