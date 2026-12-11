. "$PSScriptRoot/scripts/local.ps1"
Push-Location "$ProjectRoot/web"
try { corepack pnpm run build; Check-Exit } finally { Pop-Location }
cargo build --release --manifest-path "$ProjectRoot/Cargo.toml"
Check-Exit
