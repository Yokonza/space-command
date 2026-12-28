# Usage: .\dev.ps1 test    (any cargo command)
Push-Location $PSScriptRoot
try { & cargo @args; $code = $LASTEXITCODE } finally { Pop-Location }
exit $code
