# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowComments.cpp app/view/Comments.cpp app/view/CommentsWindow.cpp app/view/CommentImages.cpp app/view/CommentMarkup.cpp app/framework/TestDriver.cpp core/model/src/document core/model/src/file core/model-leaves/src/file core/model-api/src tools/cli tools/ui-scripts/comments-edit.mitcad-ui tools/ui-scripts/comments-edit-reopen.mitcad-ui tools/ui-scripts/comments-attachments.json
# Editing comments and replies after they were written (mitcad#3549,
# mitcad#3738) in the build VM, as tools/ui-comments-edit-test.sh on Linux:
# the shared steps tools/ui-scripts/comments-edit.mitcad-ui and
# comments-edit-reopen.mitcad-ui on a block mitcad-cli makes
# (tools/ui-scripts/comments-attachments.json) with comments and replies by
# the user and by an agent, their images real PNG files:
#   - Docked, the window narrowed to 820 x 520: Edit... on a comment (one
#     image removed, a file attached, the text changed), on an agent's reply
#     (an annotated capture added), on a reply (one image removed alone);
#     Cancel and an unchanged OK change nothing; an agent's addressed
#     comment edited stays addressed; the viewer's Remove Image.
#   - Saved: the file keeps the images with their ids, the authors and the
#     status.
#   - Opened again in the Floating layout: Edit... on a reply with a file
#     attached and removed again before OK, the text changed.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-comments-edit-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-comments-edit'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
New-Item -ItemType Directory -Force $work | Out-Null
$design = Join-Path $work 'comments-edit.mitcad'
$png = Join-Path $PSScriptRoot '../app/branding/png'
# The image file Attach Image... takes: a 256 x 256 PNG.
Copy-Item -Force (Join-Path $png 'mitcad-256.png') (Join-Path $work 'photo.png')

# The block, then C1 on the whole design by the user with two images, its
# reply 1 by the user with two, its reply 2 by an agent without any, and
# C2 on Extrude1 by the agent with one image, addressed (as the Linux
# test's jq adds them).
function Image([string]$File, [string]$Name) {
  $data = [Convert]::ToBase64String([IO.File]::ReadAllBytes((Join-Path $png $File)))
  return '{"data": "' + $data + '", "name": "' + $Name + '"}'
}
$added = @(
  ('{"cmd": "add_comment", "text": "Round these corners", "target": {"design": true}, "author": "user", ' +
   '"attachments": [' + (Image 'mitcad-128.png' 'first.png') + ', ' + (Image 'mitcad-64.png' 'second.png') + ']}'),
  ('{"cmd": "reply_comment", "id": "C1", "text": "Like these", "author": "user", ' +
   '"attachments": [' + (Image 'mitcad-48.png' 'third.png') + ', ' + (Image 'mitcad-32.png' 'fourth.png') + ']}'),
  '{"cmd": "reply_comment", "id": "C1", "text": "Which radius?", "author": "claude-code"}',
  ('{"cmd": "add_comment", "text": "Check the wall thickness", "target": {"feature": "F2"}, "author": "claude-code", ' +
   '"attachments": [' + (Image 'mitcad-96.png' 'fifth.png') + ']}'),
  '{"cmd": "address_comment", "id": "C2", "resolution": "The walls are 2 mm", "author": "claude-code"}')
$base = (Get-Content -Raw -Encoding UTF8 (Join-Path $PSScriptRoot 'ui-scripts/comments-attachments.json')).TrimEnd()
$base = $base.Substring(0, $base.LastIndexOf(']')).TrimEnd()
$commands = Join-Path $work 'design.json'
# UTF-8 without a byte order mark, which the command runner's JSON reader
# would not take.
[IO.File]::WriteAllText($commands, $base + ",`n" + ($added -join ",`n") + "`n]`n")
& $Cli run $commands --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }
$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'

# One start of MitCad on the design with a shared script; the app ends
# with it.
function Run-Phase([string]$Script, [string[]]$Arguments = @()) {
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Script.mitcad-ui"
  Ui-StartApp $Script (@('--ui=qt', '--no-mcp', '--open', $design) + $Arguments) -Docked
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail "${Script}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Script}: the driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog 'TestDriver: done' "${Script}: the shared steps"
}

# The log's line that begins with the text, not the driver's echo of a step.
function Expect-Line([string]$Text, [string]$Description) {
  if (@(Ui-LogLines | Where-Object { $_.StartsWith($Text) }).Count -eq 0) {
    Ui-Fail "${Description}: no line '$Text'"
  }
  Write-Host "ok   $Description"
}

Run-Phase 'comments-edit'
Expect-Line 'Comment C1 image A6: photo.png, image/png, 256 x 256' 'C1: an image replaced by a file'
Expect-Line 'Comment C1 reply 2 image A7: capture.png' "the agent's reply: an annotated capture added"
Expect-Line 'Comment edit unchanged: C2' 'an unchanged OK sends nothing'
Expect-Line 'Comment image removed: C2 A5' "the viewer's Remove Image"
Ui-StopApp

# The saved file: the kept images with their ids, the new ones, the texts,
# the authors and the status.
$saved = Get-Content -Raw -Encoding UTF8 $design | ConvertFrom-Json
$images = @(foreach ($image in @($saved.comment_attachments)) {
    $reply = if ($null -eq $image.reply) { 0 } else { $image.reply }
    "$($image.comment),$reply,$($image.id),$($image.name)"
  }) -join ';'
$expectedImages = 'C1,0,A2,second.png;C1,0,A6,photo.png;C1,1,A3,third.png;C1,2,A7,capture.png'
if ($images -ne $expectedImages) { Ui-Fail "the saved images are $images" }
$first = $saved.comments[0]
$second = $saved.comments[1]
$texts = @($first.text, $first.replies[0].text, $first.replies[1].text, $first.replies[1].author,
  $second.status, $second.resolution, $second.author) -join '|'
$expectedTexts = 'Round these corners 2 mm|Like these|Which radius, 2 or 3 mm?|claude-code|addressed|The walls are 2 mm|claude-code'
if ($texts -ne $expectedTexts) { Ui-Fail "the saved comments are $texts" }
Write-Host 'ok   saved: the kept images with their ids, the new ones, the authors and the status'

Run-Phase 'comments-edit-reopen' @('--chrome=floating')
Expect-Line 'Comment C1 reply 1: user: Like this one' 'the Floating layout: a reply edited'
if (@(Ui-LogLines | Where-Object { $_.StartsWith('Recompute failed') }).Count -gt 0) { Ui-Fail 'a recompute failed' }
Ui-StopApp
Write-Host 'PASS: editing comments and replies (mitcad#3549)'
