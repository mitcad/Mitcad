# SPDX-License-Identifier: MIT
# check-all sources: app/report app/files/MainWindowFiles.cpp app/MainWindow.cpp core/cloud tools/cli
# Send Feedback with the file the open design was imported from
# (mitcad#4670) in the build VM, as tools/ui-feedback-imported-test.sh on
# Linux: the shared input scripts tools/ui-scripts/feedback-imported*.mitcad-ui
# on the files test_exchange writes:
#   1. --open of designed.ipt (an import without errors): The imported file
#      and The design offered off, both turned on; the design's zip carries
#      the file under mitcad-report/imported/ byte for byte.
#   2. --open of top.iam (one file missing: an error row): both start on;
#      the zip carries top.iam byte for byte.
#   3. --open of a MitCad design: no imported file offered.
#   4. designed.ipt on the e-mail route, the issue's limit lowered below
#      its size (MITCAD_TEST_ATTACHMENT_LIMIT, mitcad#5115): too large to
#      attach, to be e-mailed, with the issue's text.
#   5. designed.ipt to the stand-in for MitCad Cloud (mitcad-cli cloud
#      test-server --scenario feedback), its limit 50 MB, the issue's still
#      lowered: checked against MitCad Cloud's limit (mitcad#5115) and sent
#      as a private attachment of the design's part.
#   6. The same without an account (mitcad#5194): the preview checks it
#      against the stand-in's public 50 MB limit. Send registers this
#      computer, reads its policy and sends the file as a private
#      attachment of the design's part.
#   7. three.iam, an assembly of three parts (mitcad#7096): over the
#      stand-in's limit once packed, the report goes without the files; the
#      next one carries one private zip with the four files and their list.
#      Unpacked, the assembly finds all its parts.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-feedback-imported-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-TestExchange build\dev\core\test_exchange.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$TestExchange = '',
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-feedback-imported'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
if (-not $TestExchange) { $TestExchange = Join-Path (Split-Path $script:UiApp) 'test_exchange.exe' }
if (-not (Test-Path $TestExchange)) { Ui-Fail "no $TestExchange" }
Add-Type -AssemblyName System.IO.Compression.FileSystem
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$part = Join-Path $work 'designed.ipt'
& $TestExchange --write-ipt-design $part
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the part with a design was not written' }
& $TestExchange --write-iam (Join-Path $work 'iam')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the test assemblies were not written' }
$top = Join-Path $work 'iam\top.iam'
$block = Join-Path $work 'block.mitcad'
$blockJson = Join-Path $work 'block.json'
Set-Content -Path $blockJson -Encoding ASCII -Value '[{"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0], "length": 10, "width": 10, "height": 5, "operation": "new_body"}}]'
& $Cli run $blockJson --save $block | Out-Null
if ($LASTEXITCODE -ne 0) { Ui-Fail 'mitcad-cli (block)' }
$env:MITCAD_TEST_WORK = $work -replace '\\', '/'
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_LOG_URLS = '1'

# Runs the application with a shared script and waits for its driver.
function Run-Script([string]$Name, [string]$Script, [string]$Open, [string]$What) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Script"
  Ui-StartApp $Name @('--ui=qt', '--no-mcp', '--open', $Open)
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(480000)) { Ui-Fail "$What driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "$What driver failed (exit code $exitCode)"
  }
}

# The SHA-256 of bytes, as hex.
function Hash-Bytes([byte[]]$Bytes) {
  $sha = [System.Security.Cryptography.SHA256]::Create()
  try { return ([BitConverter]::ToString($sha.ComputeHash($Bytes)) -replace '-', '').ToLowerInvariant() }
  finally { $sha.Dispose() }
}

# The design's zip this run showed carries `$Entry`, the file `$File` byte
# for byte.
function Expect-ZipCarries([string]$Entry, [string]$File) {
  $zipPath = $null
  foreach ($line in (Ui-LogLines)) {
    if ($line -match '^Report design zip shown: (.+), [0-9]+ bytes') { $zipPath = $Matches[1] }
  }
  if (-not $zipPath -or -not (Test-Path $zipPath)) { Ui-Fail "no design zip shown for $Entry" }
  $zip = [System.IO.Compression.ZipFile]::OpenRead($zipPath)
  try {
    $found = $zip.GetEntry($Entry)
    if ($null -eq $found) { Ui-Fail "$Entry is not in $zipPath" }
    $stream = $found.Open()
    $memory = New-Object System.IO.MemoryStream
    try { $stream.CopyTo($memory) } finally { $stream.Dispose() }
    $inZip = Hash-Bytes $memory.ToArray()
  } finally { $zip.Dispose() }
  if ($inZip -ne (Hash-Bytes ([System.IO.File]::ReadAllBytes($File)))) { Ui-Fail "$Entry is not the file byte for byte" }
  Write-Host "ok   the zip carries $Entry byte for byte"
}

Run-Script 'feedback-imported' 'feedback-imported.mitcad-ui' $part 'designed.ipt'
Ui-ExpectLog 'TestDriver: done' 'designed.ipt: The imported file offered off, sent in the zip'
Expect-ZipCarries 'mitcad-report/imported/designed.ipt' $part
Ui-StopApp

Run-Script 'feedback-imported-errors' 'feedback-imported-errors.mitcad-ui' $top 'top.iam'
Ui-ExpectLog 'TestDriver: done' 'top.iam: The design and The imported file on, sent in the zip'
Expect-ZipCarries 'mitcad-report/imported/top.iam' $top
Ui-StopApp

Run-Script 'feedback-imported-none' 'feedback-imported-none.mitcad-ui' $block 'block.mitcad'
Ui-ExpectLog 'TestDriver: done' 'a MitCad design: no imported file offered'
Ui-StopApp

# The issue's limit below the file's size, the stand-in's far above it: a
# file between the two limits (mitcad#5115), for this run and the next.
$sourceBytes = (Get-Item $part).Length
$issueLimit = [long][math]::Floor($sourceBytes / 2)
$cloudLimit = 50000000
if ($issueLimit -le 0 -or $sourceBytes -ge $cloudLimit) { Ui-Fail "designed.ipt ($sourceBytes bytes) does not fit between the limits" }
$env:MITCAD_TEST_ATTACHMENT_LIMIT = "$issueLimit"
Run-Script 'feedback-imported-limit' 'feedback-imported-limit.mitcad-ui' $part 'designed.ipt by e-mail'
Ui-ExpectLog 'TestDriver: done' 'designed.ipt: over the issue limit, to be e-mailed'
Ui-StopApp

$addressFile = Join-Path $work 'address'
$server = Start-Process -FilePath $Cli -ArgumentList @('cloud', 'test-server', '--address-file', "`"$addressFile`"", '--scenario', 'feedback') `
  -PassThru -WindowStyle Hidden -RedirectStandardOutput (Join-Path $work 'server.log')
try {
  for ($i = 0; $i -lt 100 -and -not (Test-Path $addressFile); $i++) { Start-Sleep -Milliseconds 100 }
  if (-not (Test-Path $addressFile)) { Ui-Fail 'the stand-in service did not start' }
  $env:MITCAD_CLOUD_SERVICE = (Get-Content -Raw $addressFile).Trim()
  $null = Invoke-RestMethod -Method Post -ContentType 'application/json' -Body "{`"max_report_bytes`": $cloudLimit}" `
    -Uri "$($env:MITCAD_CLOUD_SERVICE)/fake/feedback-policy"
  $env:MITCAD_TEST_KEYCHAIN = 'off'
  $env:MITCAD_TEST_CLOUD_ENABLED = '1'
  $env:MITCAD_TEST_CLOUD_BROWSER = 'curl.exe -s -L -o NUL'
  $sourceHash = Hash-Bytes ([System.IO.File]::ReadAllBytes($part))
  # The stand-in's one report of that title carries designed.ipt byte for
  # byte, private, in the design's part.
  $standInHolds = {
    param([string]$Title)
    $state = Invoke-RestMethod -Method Post -ContentType 'application/json' -Body '{}' -Uri "$($env:MITCAD_CLOUD_SERVICE)/fake/feedback"
    $sent = @($state.reports | Where-Object { $_.title -eq $Title })
    if ($sent.Count -ne 1) { Ui-Fail "one report '$Title' with the imported file expected at the stand-in" }
    $file = @($sent[0].attachments | Where-Object { $_.name -eq 'designed.ipt' })
    if ($file.Count -ne 1 -or $file[0].section -ne 'design' -or $file[0].visibility -ne 'private' -or -not $file[0].stored) {
      Ui-Fail "'$Title': the imported file is not a stored, private attachment of the design part"
    }
    if ($file[0].sha256 -ne $sourceHash) { Ui-Fail "'$Title': the stand-in's copy is not the file byte for byte" }
    Write-Host "ok   '$Title': the stand-in holds the imported file whole and private"
    if ((Hash-Bytes ([System.IO.File]::ReadAllBytes($part))) -ne $sourceHash) { Ui-Fail 'the imported file changed or moved' }
    Write-Host 'ok   the imported file is left where it was'
  }
  Run-Script 'feedback-imported-cloud' 'feedback-imported-cloud.mitcad-ui' $part 'designed.ipt to MitCad Cloud'
  Ui-ExpectLog 'TestDriver: done' 'designed.ipt: sent to MitCad Cloud with the imported file'
  & $standInHolds 'Bug: Imported part to the cloud'
  Ui-StopApp
  # 6. Without an account (mitcad#5149): the sign-in above was kept for its
  # run only (MITCAD_TEST_KEYCHAIN=off).
  Run-Script 'feedback-imported-noaccount' 'feedback-imported-noaccount.mitcad-ui' $part `
    'designed.ipt to MitCad Cloud without an account'
  Ui-ExpectLog 'TestDriver: done' 'designed.ipt: sent to MitCad Cloud without an account with the imported file'
  & $standInHolds 'Bug: Imported part without an account'
  Ui-StopApp
  # 7. An assembly with the files its import read (mitcad#7096): over the
  # limit for the first report, the service's own limit after it.
  $null = Invoke-RestMethod -Method Post -ContentType 'application/json' -Body '{"max_report_bytes": 2000, "limited_reports": 1}' `
    -Uri "$($env:MITCAD_CLOUD_SERVICE)/fake/feedback-policy"
  Remove-Item Env:\MITCAD_TEST_ATTACHMENT_LIMIT
  Run-Script 'feedback-imported-assembly' 'feedback-imported-assembly.mitcad-ui' (Join-Path $work 'iam\report\assembly\three.iam') `
    'three.iam to MitCad Cloud'
  Ui-ExpectLog 'TestDriver: done' 'three.iam: sent to MitCad Cloud with the files its import read'
  $zipPath = Join-Path $work 'three.zip'
  Invoke-WebRequest -UseBasicParsing -Method Post -ContentType 'application/json' -OutFile $zipPath `
    -Body '{"title": "Bug: Assembly to the cloud", "name": "three.zip"}' -Uri "$($env:MITCAD_CLOUD_SERVICE)/fake/feedback-file"
  $unpacked = Join-Path $work 'unpacked'
  [System.IO.Compression.ZipFile]::ExtractToDirectory($zipPath, $unpacked)
  $names = @(Get-ChildItem -Recurse -File $unpacked | ForEach-Object { $_.FullName.Substring($unpacked.Length + 1) -replace '\\', '/' } | Sort-Object)
  $expected = @('assembly/base-three.ipt', 'assembly/sub/cap-three.ipt', 'assembly/three.iam', 'mitcad-files.json', 'parts/pillar-three.ipt' | Sort-Object)
  if (($names -join ' ') -ne ($expected -join ' ')) { Ui-Fail "the zip holds $($names -join ', ')" }
  Write-Host 'ok   one zip: the four files and their list, nothing else'
  $listed = (& $Cli import-iam (Join-Path $unpacked 'assembly\three.iam') --list-files) -join "`n"
  if ($listed -notmatch 'Files of assembly three\.iam: 0 missing') { Ui-Fail "the unpacked assembly misses files: $listed" }
  Write-Host 'ok   the unpacked assembly finds its parts'
  Ui-StopApp
} finally {
  if ($server -and -not $server.HasExited) { Stop-Process -Id $server.Id -Force -ErrorAction SilentlyContinue }
}
Write-Host 'PASS: Send Feedback with the imported file'
