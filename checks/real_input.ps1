# Waits for the screen turn, then runs the Hands tests that move the real mouse and type, inside our own test window only.
# They take a few seconds. Do not touch the mouse while they run: it would count as taking over.
$env:CARGO_BUILD_JOBS = 4
Push-Location (Join-Path $PSScriptRoot "..")
try { & python -I checks/agents.py --turn cargo test -p sc-hands --release --test real -- --ignored --test-threads=1 --nocapture; $code = $LASTEXITCODE } finally { Pop-Location }
exit $code
