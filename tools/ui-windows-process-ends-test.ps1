# SPDX-License-Identifier: MIT
# check-all sources: app/report/CrashHandler.cpp app/report/CrashModule.cpp app/report/CrashMemory.hpp
# check-all sources: app/report/FailFastReport.hpp app/framework/EndRecord.cpp app/report/ReportCenter.cpp
# The ends no handler of MitCad's is called for (mitcad#7060) in the build
# VM, each really made (MITCAD_TEST_CRASH, crash::endNow):
#   1. The workers, started alone: a fail-fast exit of each, an invalid
#      parameter, a pure virtual call, an abort and a fault under the
#      heap's lock (mitcad#7667) of the import worker.
#   2. MitCad: a fail-fast exit (a), a corrupt heap (b), an invalid
#      parameter of the C runtime (c), a stack overflow (d). Each leaves one
#      crash-<time>-<pid>.dmp beside the session log and one report; the
#      next start, which makes the next end, offers the report instead of
#      the notice of an unexpected end.
#   3. MitCad killed from outside, as the task manager does (e): no dump, no
#      report; the next start's log says that Windows knows nothing of it.
# For each end a line "left ..." says what there was: read it in the test's
# output when a step fails.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-process-ends-test.ps1 -App build\dev\mitcad.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-process-ends'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$bin = Split-Path $script:UiApp
if (-not (Test-Path (Join-Path $bin 'mitcad-crash.dll'))) { Ui-Fail "mitcad-crash.dll is not beside $($script:UiApp)" }

# Folders of this run: an earlier run's files stay out of it.
$run = [Guid]::NewGuid().ToString('N')
function New-Folder([string]$Name) {
  $folder = Join-Path $script:UiOut "$run-$Name"
  New-Item -ItemType Directory -Force $folder | Out-Null
  return $folder
}

# Windows Error Reporting switched off on the machine: the crash module is
# never loaded. Said here, as nothing else would name the cause.
foreach ($root in 'HKLM:\Software', 'HKCU:\Software', 'HKLM:\Software\Policies', 'HKCU:\Software\Policies') {
  $setting = Get-ItemProperty "$root\Microsoft\Windows\Windows Error Reporting" -ErrorAction SilentlyContinue
  if ($setting -and $setting.PSObject.Properties['Disabled'] -and $setting.Disabled -ne 0) {
    Write-Host "note: Windows Error Reporting is off ($root\Microsoft\Windows\Windows Error Reporting, Disabled)"
  }
}
$service = Get-Service WerSvc -ErrorAction SilentlyContinue
if (-not $service -or "$($service.StartType)" -eq 'Disabled') { Write-Host 'note: the service WerSvc is off' }

$env:QT_FORCE_STDERR_LOGGING = '1'
$env:MITCAD_SETTINGS_DIR = $script:UiSettings
$env:MITCAD_AUTOSAVE_DIR = $script:UiAutosave
$env:MITCAD_NO_UPDATE_CHECK = '1'
$env:MITCAD_START_PAGE = '0'
$env:MITCAD_DESIGN_PRESET = 'hybrid' # no question over the offers
$env:MITCAD_LANGUAGE = 'en'
$env:MITCAD_THUMBNAIL_DIR = $script:UiThumbnails
$env:MITCAD_RESULT_STORE = 'off'
$env:MITCAD_TEST_LOG_URLS = '1'
$env:MITCAD_UNEXPECTED_END_NOTICE = '1'
foreach ($name in 'MITCAD_SESSION_LOG', 'MITCAD_DEBUG_LOG', 'MITCAD_TEST_INPUT', 'MITCAD_TEST_CRASH', 'MITCAD_CRASH_PARENT') {
  Remove-Item "Env:$name" -ErrorAction SilentlyContinue
}

# Start-End name program arguments end: the process, which ends itself by
# `end` ('' for none), with its log in $script:UiLog.
function Start-End([string]$Name, [string]$Program, [string[]]$Arguments, [string]$End) {
  $script:UiLog = Join-Path $script:UiOut "$Name.log"
  if ($End) { $env:MITCAD_TEST_CRASH = $End } else { Remove-Item Env:MITCAD_TEST_CRASH -ErrorAction SilentlyContinue }
  $script:UiProcess = Start-Process -FilePath $Program -ArgumentList $Arguments -PassThru `
    -RedirectStandardError $script:UiLog -RedirectStandardOutput (Join-Path $script:UiOut "$Name.out")
  $null = $script:UiProcess.Handle # so that its exit code can be read
}

function Wait-End([string]$Description) {
  if (-not $script:UiProcess.WaitForExit(90000)) { Ui-Fail "${Description}: the process did not end" }
  $script:UiProcess.WaitForExit()
}

# Test-Left description crashes dumps signals [message]: exactly one report
# and one dump of the ended process, the report whole and of one of the
# signals, which is then in $script:LeftSignal.
function Test-Left([string]$Description, [string]$Crashes, [string]$Dumps, [string[]]$Signals, [string]$Message = '') {
  $id = $script:UiProcess.Id
  # Written before the process is gone; the folder may show it a moment later.
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    $reports = @(Get-ChildItem -Path $Crashes -Filter "crash-*-$id.crash*")
    $files = @(Get-ChildItem -Path $Dumps -Filter "crash-*-$id.dmp")
    if ($reports.Count -gt 0 -and $files.Count -gt 0) { break }
    Start-Sleep -Milliseconds 100
  } while ($clock.ElapsedMilliseconds -lt 10000)
  $code = '0x{0:x8}' -f $script:UiProcess.ExitCode
  Write-Host "     left by ${Description}: exit code $code, reports '$($reports.Name -join ', ')', dumps '$($files.Name -join ', ')'"
  if ($reports.Count -ne 1) { Ui-Fail "${Description}: $($reports.Count) crash reports, not one" }
  if ($files.Count -ne 1) { Ui-Fail "${Description}: $($files.Count) crash dumps, not one" }
  $lines = @(Get-Content -Encoding UTF8 $reports[0].FullName)
  if ($lines[0] -cne 'MitCad crash report 1' -or $lines[-1] -cne 'end') { Ui-Fail "${Description}: the report is not whole" }
  if ($lines -cnotcontains "pid: $id") { Ui-Fail "${Description}: the report is not of process $id" }
  $script:LeftSignal = $Signals | Where-Object { $lines -ccontains "signal: $_" } | Select-Object -First 1
  if (-not $script:LeftSignal) {
    Ui-Fail "${Description}: the report's '$($lines -like 'signal: *')', not '$($Signals -join "' or '")'"
  }
  if ($Message -and -not ($lines -clike "message: *$Message*")) {
    Ui-Fail "${Description}: the report's '$($lines -like 'message: *')' does not say '$Message'"
  }
  $stack = $lines[([Array]::IndexOf($lines, 'stack:') + 1)..([Array]::IndexOf($lines, 'actions:') - 1)]
  $stack | Select-Object -First 6 | ForEach-Object { Write-Host "       $_" }
  if (@(@($stack) -match '\\mitcad(-render)?\.exe[!+]').Count -eq 0) { Ui-Fail "${Description}: no frame of MitCad's in the stack" }
  $stream = [System.IO.File]::OpenRead($files[0].FullName)
  try {
    $head = New-Object byte[] 4
    $read = $stream.Read($head, 0, 4)
  } finally { $stream.Dispose() }
  if ($read -ne 4 -or [System.Text.Encoding]::ASCII.GetString($head) -cne 'MDMP') { Ui-Fail "${Description}: the dump is no minidump" }
  Write-Host "ok   ${Description}: a report of $($script:LeftSignal) and a dump"
}

Write-Host '--- 1. The workers'
$crashes = New-Folder 'worker-crashes'
$dumps = New-Folder 'worker-dumps'
$env:MITCAD_CRASH_DIR = $crashes
$env:MITCAD_CRASH_DUMP_DIR = $dumps
$render = Join-Path $bin 'mitcad-render.exe'
foreach ($case in @(
    @('import-worker', 'fast-fail', 'FAST_FAIL', 'fail-fast code 7'),
    @('import-worker', 'invalid-parameter', 'INVALID_CRT_PARAMETER', 'invalid parameter'),
    @('import-worker', 'pure-call', 'FATAL_APP_EXIT', 'pure virtual function'),
    @('import-worker', 'abort', 'SIGABRT', ''),
    @('import-worker', 'heap-fault', 'EXCEPTION_ACCESS_VIOLATION', ''),
    @('render-worker', 'fast-fail', 'FAST_FAIL', 'fail-fast code 7'))) {
  $worker, $end, $signals, $message = $case
  $program = if ($worker -eq 'render-worker') { $render } else { $script:UiApp }
  $arguments = if ($worker -eq 'render-worker') { @('--list-devices') } else { @('--import-worker') }
  Start-End "$worker-$end" $program $arguments "$worker-$end"
  Wait-End "$worker, $end"
  Test-Left "$worker, $end" $crashes $dumps $signals $message
}
Remove-Item Env:MITCAD_CRASH_DUMP_DIR -ErrorAction SilentlyContinue

Write-Host '--- 2. MitCad: each start offers the end before it'
$logs = New-Folder 'logs'
$crashes = New-Folder 'crashes'
$env:MITCAD_DEBUG_LOG_DIR = $logs
$env:MITCAD_CRASH_DIR = $crashes
$options = @('--ui=qt', '--no-mcp', '--no-recovery', '--no-native-dialogs', '--chrome=docked')

# The start after an end that left a report: offered as a crash.
function Test-Offered([string]$Signal, [string]$Description) {
  $text = "$(Ui-LogText)"
  if ($text -cnotmatch "(?m)^Crash reports of earlier runs: \d+, the newest $Signal of the app\r?$") {
    Ui-Fail "${Description}: the next start does not find its report"
  }
  if (-not $text.Contains('Its crash dump: ')) { Ui-Fail "${Description}: the next start does not name its dump" }
  if (-not $text.Contains('Unexpected end notice not shown: a crash report is offered')) {
    Ui-Fail "${Description}: the next start does not offer the report"
  }
  Write-Host "ok   ${Description}: the next start offers its report"
}

# A damaged block's header is noise to the heap: it finds the damage, or
# faults on an address it reads there (mitcad#7667).
$before = $null
foreach ($case in @(
    @('fast-fail', 'FAST_FAIL', 'fail-fast code 7'),
    @('heap-corruption', @('HEAP_CORRUPTION', 'EXCEPTION_ACCESS_VIOLATION'), ''),
    @('invalid-parameter', 'INVALID_CRT_PARAMETER', 'invalid parameter'),
    @('stack-overflow', 'EXCEPTION_STACK_OVERFLOW', ''))) {
  $end, $signals, $message = $case
  Start-End "app-$end" $script:UiApp $options "app-$end"
  Wait-End "MitCad, $end"
  if (-not "$(Ui-LogText)".Contains("Ending for a test (MITCAD_TEST_CRASH=app-$end)")) { Ui-Fail "MitCad, ${end}: ended before its test end" }
  if ($before) { Test-Offered $before[0] $before[1] }
  Test-Left "MitCad, $end" $crashes $logs $signals $message
  $before = @($script:LeftSignal, "MitCad, $end")
}

Write-Host '--- 3. MitCad killed from outside'
Start-End 'killed' $script:UiApp $options ''
# The offer itself, shown.
Ui-ExpectLog 'Error report offered (crash)' 'the crash is offered in a window' 60
Test-Offered $before[0] $before[1]
$session = [regex]::Match("$(Ui-LogText)", '(?m)^Session log: .*\\(session-\d+-\d+-\d+)\.log\r?$')
if (-not $session.Success) { Ui-Fail 'the log does not name its session' }
$name = $session.Groups[1].Value
$killed = $script:UiProcess.Id
Ui-StopApp
if (@(Get-ChildItem -Path $logs -Filter "crash-*-$killed.dmp").Count -ne 0) { Ui-Fail 'a crash dump of a killed MitCad' }

# The reports of step 2 are not this start's subject.
$env:MITCAD_CRASH_DIR = New-Folder 'crashes-after-kill'
Start-End 'after-kill' $script:UiApp $options ''
Ui-ExpectLog "Previous session ended unexpectedly: $name" 'the killed session is named' 60
Ui-ExpectLog "How $name ended: nothing is known: Windows recorded neither a crash nor a hang of it" `
  'and the log says that nothing is known of its end' 30
Ui-ExpectLog 'Unexpected end notice shown: ' 'the notice, not a crash''s offer' 30
Ui-StopApp
foreach ($variable in 'MITCAD_UNEXPECTED_END_NOTICE', 'MITCAD_DEBUG_LOG_DIR', 'MITCAD_CRASH_DIR') {
  Remove-Item "Env:$variable" -ErrorAction SilentlyContinue
}
Write-Host 'PASS: UI Windows ends of the process that no handler is called for'
