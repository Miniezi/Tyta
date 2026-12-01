. "$PSScriptRoot/scripts/local.ps1"
foreach ($tool in 'cargo','node','corepack','py') { Get-Command $tool -ErrorAction Stop | Out-Null }
New-Item -ItemType Directory -Force $LocalRoot | Out-Null
Push-Location "$ProjectRoot/web"
try { corepack pnpm install --frozen-lockfile; Check-Exit } finally { Pop-Location }
