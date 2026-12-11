. "$PSScriptRoot/scripts/local.ps1"
if (Get-LocalServer) { throw 'Локальный сервер уже работает' }
if (!(Test-Path "$env:ORBITA_WEB_ROOT/index.html") -or !(Test-Path $BinaryPath)) { throw 'Сначала запустите setup.ps1 и build.ps1' }
New-Item -ItemType Directory -Force $LocalRoot | Out-Null
$env:ORBITA_STOP_FILE = Join-Path $LocalRoot ("stop-" + [guid]::NewGuid())
$proc = Start-Process -FilePath $BinaryPath -WorkingDirectory $ProjectRoot -PassThru -RedirectStandardError "$LocalRoot/core.log" -RedirectStandardOutput "$LocalRoot/stdout.log"
@{id=$proc.Id;started=$proc.StartTime.ToUniversalTime().Ticks.ToString();stop=$env:ORBITA_STOP_FILE} | ConvertTo-Json | Set-Content $RunRecord
for ($i=0; $i -lt 30; $i++) {
 if ($proc.HasExited) { throw 'Ошибка запуска. См. local/core.log' }
 try { $r=Invoke-RestMethod "$env:ORBITA_TEST_ORIGIN/health" -TimeoutSec 1; if ($r.service -eq 'orbita-core') { Write-Output $env:ORBITA_TEST_ORIGIN; return } } catch {}
 Start-Sleep -Milliseconds 250
}
throw 'Сервер не подтвердил готовность. Проверьте local/core.log'
