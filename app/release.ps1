# Release build and NSIS installer: .\app\release.ps1  (results in target\x86_64-pc-windows-gnullvm\release\bundle\nsis and \portable)
$env:CARGO_BUILD_JOBS = 2
Push-Location $PSScriptRoot\..
. "$PSScriptRoot\..\checks\script_lib.ps1"
# r36n: with the key (made by checks\release.ps1) the build also makes the signed update files; never printed.
$key = 'D:\build\keys\space-command-updater.key'
$updates = @()
if (Test-Path $key) { $env:TAURI_SIGNING_PRIVATE_KEY = (Get-Content $key -Raw).Trim(); $updates = '--config', 'tauri.updater.json' }
else { Write-Host "No update key in D:\build\keys, so this build makes no update files. checks\release.ps1 makes the key." }
try {
    $steps = @(
        { node app/catalog.mjs },
        { npm --prefix ui run build },
        { cargo build --release -p sc-hands --bin sc-hands },
        # tauri-build looks for the DLLs of tauri.release.json before cargo has to have made them, so in an empty folder
        # they come first: sc-voice brings those of the voice, the step before it this one. Two commands: named beside a
        # package of ours, cargo does not find webview2-com-sys.
        { cargo build --release -p webview2-com-sys },
        { cargo build --release -p sc-voice },
        { Copy-Item (Get-ChildItem target\x86_64-pc-windows-gnullvm\release\build -Recurse -Filter WebView2Loader.dll | Where-Object FullName -like '*\x64\*' | Select-Object -First 1).FullName target\x86_64-pc-windows-gnullvm\release\ },
        { Set-Location app; npx --yes @tauri-apps/cli@$TauriCli build --target x86_64-pc-windows-gnullvm --bundles nsis --config tauri.release.json @updates },
        { $conf = Get-Content tauri.conf.json -Raw | ConvertFrom-Json; $v = ((Get-Content ..\Cargo.toml) -match '^version\s*=' | Select-Object -First 1) -replace '.*"(.+)".*', '$1'
          Write-Host (Update-Manifest "..\target\x86_64-pc-windows-gnullvm\release\bundle\nsis\Space Command_${v}_x64-setup.exe" $v $conf.plugins.updater.endpoints[0] ..\CHANGELOG.md); $global:LASTEXITCODE = 0 },
        # The same files as a portable zip.
        { powershell -NoProfile -ExecutionPolicy Bypass -File portable.ps1 }
    )
    foreach ($s in $steps) { & $s; if ($LASTEXITCODE -ne 0) { throw "failed: $s" } }
} finally { Pop-Location; Remove-Item Env:TAURI_SIGNING_PRIVATE_KEY -ErrorAction SilentlyContinue }
