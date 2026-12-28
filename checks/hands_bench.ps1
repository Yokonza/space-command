# Prints Hands speed on our own test window: read, picture, click, clicks per minute, stop delay.
# It moves the pointer inside the test window for a few seconds. Do not touch the mouse meanwhile.
$env:CARGO_BUILD_JOBS = 4
Push-Location (Join-Path $PSScriptRoot "..")
try {
    & cargo build -q --release -p sc-hands --bins --examples
    if ($LASTEXITCODE -eq 0) { & cargo run -q --release -p sc-hands --example bench }
    $code = $LASTEXITCODE
} finally { Pop-Location }
exit $code
