# Starts the packaged app through its launcher and opens a recording in the curve editor's endpoints.
param([Parameter(Mandatory)] [string] $App, [Parameter(Mandatory)] [string] $Audio)
$ErrorActionPreference = "Stop"
$url = "http://127.0.0.1:8737"
$bat = Join-Path (Resolve-Path $App) "Start Dopplerprint.bat"

function Start-App([string] $log) {
    Set-Content "$env:RUNNER_TEMP\answer.txt" "n"
    Start-Process $bat -PassThru -RedirectStandardInput "$env:RUNNER_TEMP\answer.txt" -RedirectStandardOutput $log
}

$first = "$env:RUNNER_TEMP\first.log"
Start-App $first | Out-Null
$info = $null
foreach ($i in 1..30) {
    try { $info = Invoke-RestMethod "$url/api/info"; break } catch { Start-Sleep 1 }
}
Get-Content $first
if (-not $info) { throw "the app did not start" }
if (-not (Select-String -Path $first -SimpleMatch "Downloads allowed: false" -Quiet)) { throw "N was not honoured" }

$job = Invoke-RestMethod "$url/api/jobs" -Method Post -InFile $Audio -ContentType "application/octet-stream" `
    -Headers @{ "X-Filename" = "one-pass.mp3"; "X-Locate" = "%7B%7D" }
foreach ($i in 1..120) {
    $job = Invoke-RestMethod "$url/api/jobs/$($job.id)"
    if ($job.state -notin "queued", "running") { break }
    Start-Sleep 1
}
$job | ConvertTo-Json -Depth 6
if ($job.state -ne "done") { throw "the recording was not analysed" }

$trace = Invoke-RestMethod "$url/api/jobs/$($job.id)/trace" -Method Post -ContentType "application/json" -Body '{"settings":null}'
$trace | ConvertTo-Json -Depth 2 -Compress -WarningAction SilentlyContinue | ForEach-Object { $_.Substring(0, [Math]::Min(600, $_.Length)) }
if (-not $trace.passes) { throw "no curve was found in the example" }
if (-not (Test-Path (Join-Path $App "data\jobs"))) { throw "data is not kept beside the app" }

# Starting it again must reuse the running copy.
$second = "$env:RUNNER_TEMP\second.log"
$p = Start-App $second
if (-not $p.WaitForExit(20000)) { throw "a second copy kept running" }
if (-not (Select-String -Path $second -SimpleMatch "already running" -Quiet)) { throw "the second start was not recognised" }
if (@(Get-Process dopplerprint).Count -ne 1) { throw "more than one copy is running" }
Get-Process dopplerprint | Stop-Process
"All launcher checks passed."
