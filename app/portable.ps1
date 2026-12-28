# Portable package from a release build: .\app\portable.ps1  (run after release.ps1)
# The folder holds exactly what the installer ships (tauri.release.json resources plus the app), is zipped,
# unpacked and compared. That it starts from an empty folder is proven in the test room (checks\room\installed.mjs).
$ErrorActionPreference = 'Stop'
$root = Resolve-Path "$PSScriptRoot\.."
$rel = "$root\target\x86_64-pc-windows-gnullvm\release"
$res = (Get-Content "$PSScriptRoot\tauri.release.json" -Raw | ConvertFrom-Json).bundle.resources
$files = @('space-command.exe') + @($res.PSObject.Properties | ForEach-Object { $_.Value })
$pack = "$rel\bundle\portable\SpaceCommand"
Remove-Item $pack -Recurse -Force -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $pack | Out-Null
Copy-Item "$rel\space-command.exe" $pack
foreach ($p in $res.PSObject.Properties) { Copy-Item (Join-Path $PSScriptRoot $p.Name) (Join-Path $pack $p.Value) }
$zip = "$rel\bundle\portable\SpaceCommand-portable.zip"
Compress-Archive -Path "$pack\*" -DestinationPath $zip -Force

$try = Join-Path ([IO.Path]::GetTempPath()) "sc-portable-$PID"
Remove-Item $try -Recurse -Force -ErrorAction SilentlyContinue
Expand-Archive $zip "$try\app"
$got = @(Get-ChildItem "$try\app" -File | ForEach-Object Name | Sort-Object)
$want = @($files | Sort-Object)
if (Compare-Object $got $want) { throw "The package is not what the installer ships: has $($got -join ', ')" }
Remove-Item $try -Recurse -Force -ErrorAction SilentlyContinue
"Portable package ok: $zip ($($want.Count) files)"
