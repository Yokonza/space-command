# Small pieces of final_board.ps1 and release.ps1, apart so checks/test_script_lib.ps1 can test them with fakes.

# Closes only processes our own board runs started: scoreboard.py writes "pid start" (start as a UTC FILETIME) to the
# ledger at each launch. Both must match a live process; a reused PID has another start time. Never by name, so a
# portable Space Command or another AI's testwin is never touched. The children (sc-hands, Edge helpers) go too.
function Close-Ours([string]$Ledger, $Procs = $null, [scriptblock]$Kill = { param($id) python -I "$PSScriptRoot\end_tree.py" $id 2>&1 | Out-Null }) {
    $n = 0
    if (Test-Path $Ledger) {
        foreach ($l in Get-Content $Ledger) {
            $id, $start = "$l".Trim() -split '\s+'
            if (-not ($id -match '^\d+$' -and $start -match '^\d+$')) { continue }
            $p = if ($null -ne $Procs) { $Procs | Where-Object { $_.Id -eq [int]$id } } else { Get-Process -Id ([int]$id) -ErrorAction SilentlyContinue }
            $t = try { $p.StartTime.ToFileTimeUtc() } catch { $null }
            if ($p -and "$t" -eq $start) { & $Kill ([int]$id); $n++ }
        }
    }
    "closed $n leftover processes of ours"
}

# "brain task N run i" for every expected combination with no run.json: such a board is incomplete.
function Board-Missing($Records, [string[]]$Brains, [int[]]$Tasks, [int]$Runs) {
    $have = @{}
    foreach ($r in @($Records)) { $have["$($r.model) task $($r.task) run $($r.run)"] = 1 }
    foreach ($b in $Brains) { foreach ($t in $Tasks) { foreach ($i in 0..($Runs - 1)) {
        if (-not $have["$b task $t run $i"]) { "$b task $t run $i" } } } }
}

# $Build returns the packaging command's exit code. The old installer is deleted first, so it can never pass for a new one.
function Build-Setup([string]$Setup, [scriptblock]$Build) {
    Remove-Item $Setup -Force -ErrorAction SilentlyContinue
    if (Test-Path $Setup) { throw "the old setup could not be deleted: $Setup" }
    $code = & $Build | Select-Object -Last 1
    if ("$code" -ne '0') { throw "packaging exit $code" }
    if (-not (Test-Path $Setup)) { throw 'no setup made' }
    'built'
}

# Packaging steps that did not pass. Any one: the run stops before the installed stage, whatever setup is on disk
# (a failed packaging step can still leave an installer behind).
function Packaging-Failed($Rows) {
    @($Rows | Where-Object { $_.Step -in 'ui build', 'release build', 'portable check' -and $_.Result -ne 'pass' } | ForEach-Object { $_.Step })
}

# r39a: a release starts from an empty build folder. The log folder used to be made there before cargo ran, and cargo
# writes CACHEDIR.TAG only into a folder it makes itself; without the tag `cargo clean` refused and old parts stayed.
function Empty-Target([string]$Dir, [scriptblock]$Clean = { cmd /c "cargo clean 2>&1" }) {
    $tag = Join-Path $Dir 'CACHEDIR.TAG'
    $write = { New-Item -ItemType Directory -Force $Dir | Out-Null
        [IO.File]::WriteAllText($tag, "Signature: 8a477f597d28d172789f06886806bc55`
# This file is a cache directory tag created by cargo.`
") }
    & $write
    $said = & $Clean | Select-Object -Last 1
    $left = @(Get-ChildItem $Dir -Force -ErrorAction SilentlyContinue | ForEach-Object Name)
    if ($left) { throw "The build folder $Dir is not empty after cleaning ($($left -join ', ') left; cargo said: $said). Close what uses it or empty it, then run again. Nothing was built." }
    & $write
}

# The one tool from npm that builds and signs what we ship: an exact version, never the newest of the day (SC-32).
$TauriCli = '2.13.1'

# r36n: the update signing key, made once in $Keys (outside the repository; never printed, never logged). Its public
# part goes into tauri.conf.json (plugins.updater.pubkey), the one place the app reads it.
function Update-Key([string]$Keys, [string]$Conf, [scriptblock]$Generate = { param($k) npx --yes @tauri-apps/cli@$TauriCli signer generate --ci -w $k *> $null }) {
    $key = Join-Path $Keys 'space-command-updater.key'
    $made = -not (Test-Path $key)
    if ($made) {
        New-Item -ItemType Directory -Force $Keys | Out-Null
        & $Generate $key
        if (-not ((Test-Path $key) -and (Test-Path "$key.pub"))) { throw 'the update key could not be made' }
    }
    $pub = (Get-Content "$key.pub" -Raw).Trim()
    if ($pub -notmatch '^[A-Za-z0-9+/=]+$') { throw "the public key in $key.pub is not plain base64" }
    $t = [IO.File]::ReadAllText($Conf)
    $new = $t -replace '"pubkey":\s*"[^"]*"', "`"pubkey`": `"$pub`""
    if ($new -ne $t) { [IO.File]::WriteAllText($Conf, $new) }
    "$(if ($made) { 'new key pair made' } else { 'key found' }); public part in tauri.conf.json"
}

# Stops a release whose version has no part of its own in the changelog, or one that is still a draft.
function Changelog-Ready([string]$Changelog, [string]$Version) {
    $part = [regex]::Match([IO.File]::ReadAllText((Resolve-Path $Changelog).Path), "(?ms)^## $([regex]::Escape($Version))[ \t]*\r?$.*?(?=^## |\z)")
    if (-not $part.Success) { throw "$Changelog has no part '## $Version', so nothing was emptied or built" }
    if ($part.Value -cmatch '\[(CHECK|NUMBERS)') { throw "the part '## $Version' of $Changelog still holds '$($Matches[0])', so nothing was emptied or built" }
}

# r36n: latest.json for the update address, beside the signed setup. Notes: the first sentence of the newest three
# changelog lines. Without a .sig (no key at build time) there is nothing to make.
# GitHub names an uploaded file with dots for spaces, so the address does too.
function Update-Manifest([string]$Setup, [string]$Version, [string]$Endpoint, [string]$Changelog) {
    if (-not (Test-Path "$Setup.sig")) { return 'no update files: the build had no key' }
    $base = $Endpoint.Substring(0, $Endpoint.LastIndexOf('/') + 1)
    $notes = @((Get-Content $Changelog) -match '^- ' | Select-Object -First 3 | ForEach-Object { "- " + (($_ -replace '^- ', '') -split '(?<=\.) ')[0] }) -join "`n"
    $m = [ordered]@{ version = $Version; notes = $notes; pub_date = (Get-Date).ToUniversalTime().ToString('yyyy-MM-ddTHH:mm:ssZ')
        platforms = @{ 'windows-x86_64' = @{ signature = (Get-Content "$Setup.sig" -Raw).Trim(); url = $base + [uri]::EscapeDataString(((Split-Path $Setup -Leaf) -replace ' ', '.')) } } }
    # Full path: .NET reads a relative one from the process's folder, not from where the script stands.
    $out = Join-Path (Resolve-Path (Split-Path $Setup)).Path 'latest.json'
    [IO.File]::WriteAllText($out, ($m | ConvertTo-Json -Depth 4))
    "latest.json made$(if ($Endpoint -match '\.invalid/') { '; the update address in tauri.conf.json is not set yet' })"
}

# The finished files for the owner in $Dir. What is there of another version goes to old-<version> first, whole, so the
# owner can go back. Nothing kept there is ever replaced; a move cut off in the middle goes on with what is left.
function Hand-Over([string]$Dir, [string]$Setup, [string]$Zip, [string]$Version, [string]$Commit, $Rows) {
    New-Item -ItemType Directory -Force $Dir -ErrorAction Stop | Out-Null
    $old = @(Get-ChildItem -LiteralPath $Dir -File | Where-Object { $_.Name -match '_(\d+\.\d+\.\d+)_x64-setup\.exe$' -and $Matches[1] -ne $Version })
    if ($old.Count -gt 1) { throw "two older setups in ${Dir}: $($old.Name -join ', ')" }
    if ($old) {
        $null = $old[0].Name -match '_(\d+\.\d+\.\d+)_'
        $keep = Join-Path $Dir "old-$($Matches[1])"
        # The setup last: while it is here, the move is not finished.
        $move = @(Get-ChildItem -LiteralPath $Dir -File | Where-Object { $_.Name -ne $old[0].Name }) + $old
        $twice = @($move | Where-Object { Test-Path -LiteralPath (Join-Path $keep $_.Name) })
        if ($twice) { throw "$keep already has $($twice.Name -join ', '), so nothing was moved or copied" }
        New-Item -ItemType Directory -Force $keep -ErrorAction Stop | Out-Null
        foreach ($f in $move) { Move-Item -LiteralPath $f.FullName $keep -ErrorAction Stop }
    }
    $lines = foreach ($f in $Setup, $Zip) {
        Copy-Item -LiteralPath $f $Dir -Force -ErrorAction Stop
        $there = Join-Path $Dir (Split-Path $f -Leaf)
        $h = (Get-FileHash -LiteralPath $there -Algorithm SHA256).Hash
        if ($h -ne (Get-FileHash -LiteralPath $f -Algorithm SHA256).Hash) { throw "the copy $there is not the same file" }
        "sha256 $($h.ToLower())  $(Split-Path $f -Leaf)"
    }
    @("Space Command $Version", "Commit $Commit", "Made $(Get-Date -Format 'yyyy-MM-dd HH:mm')") + $lines + @('', 'Release checks:') + @($Rows | ForEach-Object { "$($_.Result)  $($_.Step)  $($_.Detail)" }) |
        Set-Content -LiteralPath (Join-Path $Dir 'BUILD.txt') -Encoding UTF8 -ErrorAction Stop
    "$Version is in $Dir$(if ($old) { "; the version before is in $keep" })"
}
