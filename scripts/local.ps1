$ErrorActionPreference = 'Stop'
$ProjectRoot = Split-Path $PSScriptRoot -Parent
$LocalRoot = Join-Path $ProjectRoot 'local'
$BinaryPath = Join-Path $ProjectRoot 'target/release/orbita-core.exe'
$RunRecord = Join-Path $LocalRoot 'process.json'
$env:ORBITA_DB = Join-Path $LocalRoot 'orbita.sqlite'
$env:ORBITA_FILES = Join-Path $LocalRoot 'files'
$env:ORBITA_WEB_ROOT = Join-Path $ProjectRoot 'web/dist'
$env:ORBITA_TEST_ORIGIN = 'http://127.0.0.1:8793'
$env:ORBITA_ALLOW_TEST_WRITES = 'YES'
function Check-Exit { if ($LASTEXITCODE -ne 0) { throw "Команда завершилась с кодом $LASTEXITCODE" } }
function Get-LocalServer {
 if (!(Test-Path $RunRecord)) { return }
 $record = Get-Content -Raw $RunRecord | ConvertFrom-Json
 $proc = Get-Process -Id $record.id -ErrorAction SilentlyContinue
 if ($proc -and $proc.Path -eq $BinaryPath -and $proc.StartTime.ToUniversalTime().Ticks.ToString() -eq $record.started) { return $proc }
}
