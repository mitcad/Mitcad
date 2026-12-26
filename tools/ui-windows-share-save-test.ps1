# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindow.cpp app/report core/model/src/file core/model-leaves/src/file core/ffi/src/lib.rs
# check-all sources: tools/ui-scripts/share-save.mitcad-ui tools/cli
# Save and Save As on a network share (mitcad#4218) in the build VM, by the
# driver script tools/ui-scripts/share-save.mitcad-ui. The design is in a
# folder of the test's own reached through the drive's loopback share
# (\\localhost\C$\...: the steps go through the SMB server and its sharing
# rules), opened from there as a design on a NAS is. A stand-in for a sync
# client (a background job) opens design.mitcad or other.mitcad each time it
# changes, letting others only read it, and holds it for 3 seconds, as a
# sync client or a virus scanner reading a file just written does:
#   1. Save, and Save again while the file is held: both saved.
#   2. Save As over the same name while held, Save As another name and Save
#      of that one while held: saved, no temporary file left beside them.
#   3. Save As over a folder: refused; the message names the step that
#      failed with the share's path in Windows' form (\\localhost\...).
#   4. Send Feedback right after it: the report's recent actions carry the
#      failure's text (MITCAD_TEST_LOG_URLS: the issue form's address is
#      logged, no browser opens).
# The loopback share must be reachable (an administrator's account with the
# drive's administrative share, as Windows has by default).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-share-save-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-share-save'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

$tracker = 'https://tracker.test/mitcad/issues'
Ui-Init $App $Out $QtBin @{ 'reports/issueUrl' = $tracker }
Add-Type -AssemblyName System.Web

$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$work = (Resolve-Path $work).Path
if ($work -notmatch '^([A-Za-z]):\\(.*)$') { Ui-Fail "the work folder $work is not on a drive" }
$share = '\\localhost\' + $Matches[1] + '$\' + $Matches[2]
if (-not (Test-Path -LiteralPath $share)) {
  Ui-Fail "the work folder cannot be reached through the loopback share $share"
}
Write-Host "ok   the work folder through the share: $share"

# The design, made locally, and a folder where Save As writes its copy.
$designJson = Join-Path $script:UiOut 'design.json'
Set-Content -Path $designJson -Encoding ASCII -Value '[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 10, "width": 10, "height": 5, "operation": "new_body"}}]'
& $Cli run $designJson --save (Join-Path $work 'design.mitcad') | Out-Null
if ($LASTEXITCODE -ne 0) { Ui-Fail 'mitcad-cli (the design)' }
New-Item -ItemType Directory -Force (Join-Path $work 'copy.mitcad') | Out-Null

# The stand-in for a sync client, through the share.
$holderLog = Join-Path $script:UiOut 'holder.log'
$holderStop = Join-Path $script:UiOut 'holder.stop'
Remove-Item -Force $holderLog, $holderStop -ErrorAction SilentlyContinue
$holder = Start-Job -ArgumentList $share, $holderLog, $holderStop -ScriptBlock {
  param([string]$Dir, [string]$Log, [string]$Stop)
  $names = @('design.mitcad', 'other.mitcad')
  $seen = @{}
  foreach ($name in $names) { $seen[$name] = [IO.File]::GetLastWriteTimeUtc((Join-Path $Dir $name)) }
  Add-Content -LiteralPath $Log 'watching'
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while (-not (Test-Path -LiteralPath $Stop) -and $clock.Elapsed.TotalSeconds -lt 600) {
    foreach ($name in $names) {
      $path = Join-Path $Dir $name
      $time = [IO.File]::GetLastWriteTimeUtc($path)
      if ($time -eq $seen[$name]) { continue }
      try {
        $file = [IO.File]::Open($path, [IO.FileMode]::Open, [IO.FileAccess]::Read, [IO.FileShare]::Read)
      } catch {
        # Being replaced right now: the next round.
        continue
      }
      $seen[$name] = $time
      Add-Content -LiteralPath $Log "held $name"
      Start-Sleep -Milliseconds 3000
      $file.Dispose()
      Add-Content -LiteralPath $Log "released $name"
    }
    Start-Sleep -Milliseconds 50
  }
}
$clock = [Diagnostics.Stopwatch]::StartNew()
while (-not ((Test-Path -LiteralPath $holderLog) -and
             (Select-String -LiteralPath $holderLog -Pattern '^watching$' -Quiet))) {
  if ($holder.State -ne 'Running' -or $clock.ElapsedMilliseconds -gt 60000) {
    Ui-Fail "the stand-in for a sync client did not start: $((Receive-Job $holder 2>&1) -join ' / ')"
  }
  Start-Sleep -Milliseconds 100
}
Write-Host 'ok   the stand-in for a sync client watches the share'

# Forward slashes, as the app writes paths: //localhost/C$/...
$env:MITCAD_TEST_SHARE = $share.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_LOG_URLS = '1'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/share-save.mitcad-ui'
try {
  Write-Host '--- Save and Save As on the share while the stand-in holds the file; a refused save in a report'
  Ui-StartApp 'share-save' @('--ui=qt', '--no-mcp', '--open', (Join-Path $share 'design.mitcad'))
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(300000)) { Ui-Fail 'the driver timed out' }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' 'the steps'
} finally {
  Set-Content -LiteralPath $holderStop 'stop'
  $null = Wait-Job $holder -Timeout 15
  Remove-Job $holder -Force -ErrorAction SilentlyContinue
}

$held = @(Get-Content -LiteralPath $holderLog)
$designHolds = @($held | Where-Object { $_ -eq 'held design.mitcad' }).Count
$otherHolds = @($held | Where-Object { $_ -eq 'held other.mitcad' }).Count
if ($designHolds -lt 2 -or $otherHolds -lt 1) {
  Ui-Fail "the stand-in held design.mitcad $designHolds and other.mitcad $otherHolds times: $($held -join ' / ')"
}
Write-Host "ok   the stand-in held design.mitcad $designHolds times, other.mitcad $otherHolds times"

$names = @(Get-ChildItem -LiteralPath $work -Force | ForEach-Object { $_.Name } | Sort-Object)
if (($names -join ', ') -ne 'copy.mitcad, design.mitcad, other.mitcad') {
  Ui-Fail "the share's folder holds $($names -join ', '): whole files only expected"
}
if (@(Get-ChildItem -LiteralPath (Join-Path $work 'copy.mitcad') -Force).Count -ne 0) {
  Ui-Fail 'the folder copy.mitcad was changed'
}
if (-not (Select-String -LiteralPath (Join-Path $work 'design.mitcad') -SimpleMatch 'secondSave' -Quiet)) {
  Ui-Fail 'design.mitcad does not hold the second save'
}
if (-not (Select-String -LiteralPath (Join-Path $work 'other.mitcad') -SimpleMatch 'otherSave' -Quiet)) {
  Ui-Fail 'other.mitcad does not hold its save'
}
Write-Host 'ok   the saves are in the files, no temporary file left, the folder copy.mitcad as it was'

# The report sent: its body carries the failure.
$url = $null
foreach ($line in (Ui-LogLines)) {
  if ($line -match '^Open URL \(test, not opened\): (.+)$') { $url = $Matches[1] }
}
if (-not $url) { Ui-Fail 'no issue form address logged' }
if (-not $url.StartsWith("$tracker/new?")) { Ui-Fail "the report did not go to the tracker of the settings: $url" }
$body = [System.Web.HttpUtility]::ParseQueryString(([uri]$url).Query)['body']
foreach ($expected in '### Recent actions', 'command file.save_as', 'save failed: Could not save ',
                      'could not open it for writing: ') {
  if (-not $body -or -not $body.Contains($expected)) { Ui-Fail "the report sent: '$expected' missing" }
}
Write-Host "ok   the report sent carries the save's failure in its recent actions"

Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows share save test'
