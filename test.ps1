. "$PSScriptRoot/scripts/local.ps1"
cargo test --manifest-path "$ProjectRoot/Cargo.toml"
Check-Exit
py -3 -m unittest discover -s "$ProjectRoot/tests" -p 'test_*.py'
Check-Exit
node --test "$ProjectRoot/tests/events.test.mjs"
Check-Exit
Push-Location "$ProjectRoot/web"
try { corepack pnpm exec tsc --noEmit; Check-Exit } finally { Pop-Location }
