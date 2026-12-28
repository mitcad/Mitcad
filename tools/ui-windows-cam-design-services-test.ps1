# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserControllerCam.cpp app/browser/BrowserPanel.cpp app/browser/CamRows.cpp
# check-all sources: app/browser/DependenciesDialog.cpp app/browser/DependencyRows.cpp app/MainWindowComments.cpp
# check-all sources: app/files/VersionHistory.cpp app/files/VersionComparison.cpp app/files/MainWindowVersions.cpp
# check-all sources: core/model-diff/src/cam core/model-diff/src/cam.rs core/model/src/cam core/model/src/document/comments.rs
# check-all sources: core/model/src/document/comments_cam.rs core/model-commands/src/document/dependencies.rs core/model-commands/src/document/dependencies tools/cli
# check-all sources: tools/ui-scripts/cam-design-services.mitcad-ui tools/ui-scripts/cam-design-services.json
# The CAM in the design's services (mitcad#7223) in the build VM, as
# tools/ui-cam-design-services-test.sh on Linux: the shared steps
# tools/ui-scripts/cam-design-services.mitcad-ui on the design that
# mitcad-cli makes (tools/ui-scripts/cam-design-services.json): a pocket's
# feed changed and its two versions compared, where a click on the pocket
# selects its row; Dependencies... from the sketch to the pocket and back; a
# comment on the pocket, its mark on the pocket's row, and a click on it in
# the Comments panel.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-cam-design-services-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-cam-design-services'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
# Git's configuration of the test's own, without a user: the script types
# the author.
$gitConfig = Join-Path $script:UiOut 'gitconfig'
Set-Content -Encoding ascii $gitConfig ''
$env:GIT_CONFIG_GLOBAL = $gitConfig
$env:GIT_CONFIG_NOSYSTEM = '1'
foreach ($name in 'EMAIL', 'GIT_AUTHOR_NAME', 'GIT_AUTHOR_EMAIL', 'GIT_COMMITTER_NAME', 'GIT_COMMITTER_EMAIL', 'MITCAD_GIT') {
  Remove-Item "env:$name" -ErrorAction SilentlyContinue
}
$env:MITCAD_PROJECTS_DIR = Join-Path $script:UiOut 'projects'
# Outside any git checkout, under the system's temporary folder: Save to
# Project offers the design's own folder only there (mitcad#1574).
$work = Join-Path $env:TEMP ('mitcad-ui-cam-design-services-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'plate.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/cam-design-services.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
# As the log writes paths.
$env:MITCAD_TEST_WORK = $work.Replace('\', '/')
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/cam-design-services.mitcad-ui'
Ui-StartApp 'cam-design-services' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(95000)) { Ui-Fail 'the driver of the CAM in the design''s services timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the driver of the CAM in the design's services failed (exit code $exitCode)"
}
Ui-ExpectLog 'Version History selects Pocket 1: in the Browser' 'a changed feed compared, a click on its operation'
Ui-ExpectLog 'Browser comment marks: Root/CAM/Setup 1/Pocket 1' 'the commented operation''s row marked'
Ui-ExpectLog 'Comment target shown: C1: Pocket 1 (in the Browser)' 'a click on the comment selects the operation'
Ui-ExpectLog 'TestDriver: done' 'versions compared, Dependencies... from the sketch to the operation, a comment on it'
Ui-StopApp
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
Write-Host 'PASS: CAM in the design''s services'
