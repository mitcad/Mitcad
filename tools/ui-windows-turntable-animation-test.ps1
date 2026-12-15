# SPDX-License-Identifier: MIT
# check-all sources: app/view/TurntableAnimation.cpp app/view/TurntableDialog.cpp app/view/TurntableExport.cpp app/MainWindowTurntable.cpp app/MainWindowExplode.cpp app/view/Snapshot.cpp app/render/ShownScene.cpp app/framework/TestDriver.cpp tools/cli tools/ui-scripts/turntable-animation.mitcad-ui tools/ui-scripts/turntable-animation.json
# Export Turntable of an exploded view and a motion study (mitcad#3840) in the
# build VM, as tools/ui-turntable-animation-test.sh on Linux: the shared steps
# tools/ui-scripts/turntable-animation.mitcad-ui on the assembly that
# mitcad-cli makes (tools/ui-scripts/turntable-animation.json). A 3-step
# exploded view in the view's style (24 frames) and rendered with the camera
# turning and the framing following the parts (6 frames), a motion study in
# the view's style (21 frames) and rendered (5 frames), the design as it was
# after each; with an FFmpeg program on the PATH also the MP4 videos, their
# containers read back and, with ffprobe, decoded here.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-turntable-animation-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-turntable-animation'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
# An empty folder each run (mitcad#2611): an earlier run's frames make Export
# ask to replace them, and the script waits for a line that never comes.
if (Test-Path $work) { Remove-Item -Recurse -Force $work }
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'turntable-animation.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/turntable-animation.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$ffmpeg = Get-Command ffmpeg -ErrorAction SilentlyContinue
if ($ffmpeg) {
  $env:MITCAD_FFMPEG = $ffmpeg.Source
  $env:TURNTABLE_OUTPUT = 'MP4 video and PNG frames'
  $env:TURNTABLE_EXT = '.mp4'
} else {
  Write-Host 'note: no ffmpeg on the PATH: the PNG frames only'
  $env:TURNTABLE_OUTPUT = 'PNG frames'
  $env:TURNTABLE_EXT = '-frames'
}
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '50'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/turntable-animation.mitcad-ui'
Ui-StartApp 'turntable-animation' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(600000)) { Ui-Fail 'turntable animation driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "turntable animation driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Turntable frame 12 of 24: explode Explode1 at 1.43 s' 'the exploded view under way in its middle frame'
Ui-ExpectLog 'explode-frames: 24 frames, 320 x 240' 'the exploded view: 24 frames'
Ui-ExpectLog 'explode-rendered-frames: 6 frames, 160 x 120' 'the rendered exploded view: 6 frames'
Ui-ExpectLog 'study-frames: 21 frames, 320 x 240' 'the motion study: 21 frames'
Ui-ExpectLog 'study-rendered-frames: 5 frames, 160 x 120' 'the rendered motion study: 5 frames'
Ui-ExpectLog 'explode-back-frames: 16 frames, 120 x 160' 'the out-and-back exploded view following the parts: 16 frames'
Ui-ExpectLog 'study-back-rendered-frames: 11 frames, 160 x 120' 'the out-and-back motion study following the parts: 11 frames'
if ($ffmpeg) {
  $probe = Get-Command ffprobe -ErrorAction SilentlyContinue
  $videos = @(@('explode', 24, 320, 240), @('explode-rendered', 6, 160, 120), @('study', 21, 320, 240),
              @('study-rendered', 5, 160, 120), @('explode-back', 16, 120, 160), @('study-back-rendered', 11, 160, 120))
  foreach ($video in $videos) {
    $name = $video[0]; $frames = $video[1]; $width = $video[2]; $height = $video[3]
    Ui-ExpectLog "$name.mp4: $frames frames, $width x $height" "the video $name.mp4: $frames frames of $width x $height"
    if ($probe) {
      $info = & $probe.Source -v error -select_streams v:0 -count_frames `
        -show_entries stream=nb_read_frames,width,height -of default=nw=1 (Join-Path $work "$name.mp4")
      foreach ($want in @("width=$width", "height=$height", "nb_read_frames=$frames")) {
        if (-not (@($info) -contains $want)) { Ui-Fail "$name.mp4 plays: $want not in ffprobe's answer: $info" }
      }
      Write-Host "ok   $name.mp4 plays: ffprobe decodes $frames frames of $width x $height"
    }
  }
}
Ui-ExpectLog 'TestDriver: done' 'Export Turntable of an exploded view and a motion study (mitcad#3840): every step of the script'
Ui-StopApp
Write-Host 'PASS: Export Turntable of an exploded view and a motion study (mitcad#3840)'
