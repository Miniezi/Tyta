param([ValidateRange(1,100000)][int]$Requests=400,[ValidateRange(1,64)][int]$Clients=8)
. "$PSScriptRoot/scripts/local.ps1"
$proc=Get-LocalServer
if (!$proc) { throw 'Сначала запустите start.ps1' }
$before=$proc.CPU
py -3 "$ProjectRoot/scripts/benchmark.py" $Requests $Clients
Check-Exit
$proc.Refresh()
[pscustomobject]@{WorkingSetMiB=[math]::Round($proc.WorkingSet64/1MB,2);ProcessorSeconds=$proc.CPU-$before}
