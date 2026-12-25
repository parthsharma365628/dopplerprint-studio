# Starts the packaged app through its launcher and opens a recording in the curve editor's endpoints.
param([Parameter(Mandatory)] [string] $App, [Parameter(Mandatory)] [string] $Audio)
$ErrorActionPreference = "Stop"
$url = "http://127.0.0.1:8737"
$bat = Join-Path (Resolve-Path $App) "Start Dopplerprint.bat"

function Start-App([string] $log) {
    Set-Content "$log.in" "n"  # one per start: the running copy keeps its own open
    Start-Process $bat -PassThru -RedirectStandardInput "$log.in" -RedirectStandardOutput $log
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
"Curves found: $(@($trace.passes).Count)"
if (-not $trace.passes) { throw "no curve was found in the example" }
if (-not (Test-Path (Join-Path $App "data\jobs"))) { throw "data is not kept beside the app" }

# The page itself, in the browser that comes with Windows.
$edge = "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe"
$dom = "$env:RUNNER_TEMP\page.html"
$look = "--headless=new", "--no-first-run", "--enable-unsafe-swiftshader", "--window-size=1400,900", "--user-data-dir=`"$env:RUNNER_TEMP\edge`""
$p = Start-Process $edge -ArgumentList ($look + "--virtual-time-budget=20000", "--dump-dom", "$url/#job-$($job.id)") -PassThru -RedirectStandardOutput $dom
if (-not $p.WaitForExit(120000)) { $p | Stop-Process; throw "the browser did not finish" }
$page = Get-Content $dom -Raw
if ($page -notmatch 'id="engine"[^>]*>Engine [\d.]+ ready<') { throw "the page did not reach the engine" }
if ($page -notmatch 'one-pass\.mp3') { throw "the page did not show the recording" }
if ($page -notmatch 'maplibregl-canvas') { throw "the map was not drawn" }
"The page shows the engine, the recording and the map."

# Starting it again must reuse the running copy.
$second = "$env:RUNNER_TEMP\second.log"
$p = Start-App $second
if (-not $p.WaitForExit(20000)) { throw "a second copy kept running" }
if (-not (Select-String -Path $second -SimpleMatch "already running" -Quiet)) { throw "the second start was not recognised" }
if (@(Get-Process dopplerprint).Count -ne 1) { throw "more than one copy is running" }
Get-Process dopplerprint | Stop-Process
"All launcher checks passed."
