# Starts the packaged app through its launcher, opens a recording in the curve editor's endpoints and, allowed to
# download, searches for it among real flights.
param([Parameter(Mandatory)] [string] $App, [Parameter(Mandatory)] [string] $Audio)
$ErrorActionPreference = "Stop"
$url = "http://127.0.0.1:8737"
$bat = Join-Path (Resolve-Path $App) "Start DopplerPin.bat"

function Start-App([string] $log, [string[]] $answer = "n", [string] $file = $bat) {
    Set-Content "$log.in" $answer  # one per start: the running copy keeps its own open
    Start-Process $file -PassThru -RedirectStandardInput "$log.in" -RedirectStandardOutput $log
}

# An older copy that isn't beside this one (BUG-20261226-81): its data moves only after a Y.
$far = [IO.Path]::GetFullPath((Join-Path $App "..\..\Dopplerprint\data"))
New-Item -ItemType Directory -Force $far | Out-Null
Set-Content (Join-Path $far "its-own.txt") "kept"
foreach ($answer in "n", "y") {
    $copy = "$env:RUNNER_TEMP\asks $answer"
    Copy-Item -Recurse $App $copy
    $log = "$env:RUNNER_TEMP\asks-$answer.log"
    Start-App $log @($answer, "n") "$copy\Start DopplerPin.bat" | Out-Null
    $up = $false
    foreach ($i in 1..30) { try { Invoke-RestMethod "$url/api/info" | Out-Null; $up = $true; break } catch { Start-Sleep 1 } }
    Get-Content $log
    if (-not $up) { throw "the app did not start after the answer $answer" }
    if (-not (Select-String -Path $log -SimpleMatch "Move them here?" -Quiet)) { throw "it did not ask before moving another copy's data" }
    if (-not (Select-String -Path $log -SimpleMatch "Downloads allowed: false" -Quiet)) { throw "the next question got the wrong answer" }
    if ((Test-Path "$copy\data\its-own.txt") -ne ($answer -eq "y")) { throw "the answer $answer was not honoured in the new folder" }
    if ((Test-Path "$far\its-own.txt") -ne ($answer -eq "n")) { throw "the answer $answer was not honoured in the old folder" }
    Get-Process DopplerPin | Stop-Process
    Start-Sleep 2
}
Remove-Item -Recurse -Force (Split-Path $far)

# A folder from before the rename, beside this one: its data must come along.
$old = Join-Path $App "..\Dopplerprint\data"
New-Item -ItemType Directory -Force $old | Out-Null
Set-Content (Join-Path $old "from-before.txt") "kept"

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
if (-not (Test-Path (Join-Path $App "data\from-before.txt"))) { throw "the old data folder was not brought along" }
if (Test-Path $old) { throw "the old data folder was left behind" }

# The page itself, in the browser that comes with Windows.
node "$PSScriptRoot\page.js" "$url/#job-$($job.id)" "one-pass.mp3" "$env:RUNNER_TEMP\page.png"
if ($LASTEXITCODE) { throw "the page did not load" }

# Starting it again must reuse the running copy.
$second = "$env:RUNNER_TEMP\second.log"
$p = Start-App $second
if (-not $p.WaitForExit(20000)) { throw "a second copy kept running" }
if (-not (Select-String -Path $second -SimpleMatch "already running" -Quiet)) { throw "the second start was not recognised" }
if (@(Get-Process DopplerPin).Count -ne 1) { throw "more than one copy is running" }
Get-Process DopplerPin | Stop-Process
"All launcher checks passed."

# A search near a place, with the flights downloaded: the way most people use the app. The second one reads what the
# first stored. The example was made from a real flight, so its time and place are known.
Start-Sleep 2
$third = "$env:RUNNER_TEMP\third.log"
Start-App $third "y" | Out-Null
foreach ($i in 1..30) { try { $info = Invoke-RestMethod "$url/api/info"; break } catch { Start-Sleep 1 } }
if (-not (Select-String -Path $third -SimpleMatch "Downloads allowed: true" -Quiet)) { throw "Y was not honoured" }
$form = [uri]::EscapeDataString('{"start":"2026-09-08T13:23:20Z","tolerance_s":30,"near":"40.43,-83.18","radius_km":10}')
foreach ($round in "downloading", "from the cache") {
    $began = Get-Date
    $job = Invoke-RestMethod "$url/api/jobs" -Method Post -InFile $Audio -ContentType "application/octet-stream" `
        -Headers @{ "X-Filename" = "one-pass.mp3"; "X-Locate" = $form }
    foreach ($i in 1..1200) {
        $job = Invoke-RestMethod "$url/api/jobs/$($job.id)"
        if ($job.state -notin "queued", "running") { break }
        Start-Sleep 1
    }
    "Search, $($round): $($job.state), $($job.outcome.status) in $([int]((Get-Date) - $began).TotalSeconds) s. $($job.outcome.message)"
    $job.outcome.summary | ConvertTo-Json -Depth 6
    if ($job.outcome.status -ne "found") { $job.events | Select-Object -Last 15 | ConvertTo-Json -Depth 4; throw "the search did not find the example" }
}
Get-Process DopplerPin | Stop-Process
"The search checks passed."
