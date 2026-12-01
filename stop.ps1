. "$PSScriptRoot/scripts/local.ps1"
$proc = Get-LocalServer
if (!$proc) { Write-Output 'Локальный процесс не найден'; return }
$record = Get-Content -Raw $RunRecord | ConvertFrom-Json
if ((Split-Path $record.stop -Parent) -ne $LocalRoot -or (Split-Path $record.stop -Leaf) -notmatch '^stop-[a-f0-9-]{36}$') { throw 'Недопустимый путь команды остановки' }
New-Item -ItemType File -Force $record.stop | Out-Null
if (!$proc.WaitForExit(60000)) { throw 'Сервер ещё завершает запросы' }
Remove-Item -LiteralPath $RunRecord,$record.stop
