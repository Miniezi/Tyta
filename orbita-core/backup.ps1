. "$PSScriptRoot/scripts/local.ps1"
if (Get-LocalServer) { throw 'Для согласованной копии базы и файлов остановите локальный сервер через stop.ps1' }
if (!(Test-Path $env:ORBITA_DB)) { throw 'База отсутствует' }
$destination=Join-Path $ProjectRoot ('backups/' + (Get-Date -Format 'yyyyMMdd-HHmmss-fff'))
New-Item -ItemType Directory $destination | Out-Null
py -3 "$ProjectRoot/scripts/backup.py" $env:ORBITA_DB $destination
Check-Exit
if (Test-Path $env:ORBITA_FILES) { Copy-Item -Recurse $env:ORBITA_FILES "$destination/files" }
Write-Output $destination
