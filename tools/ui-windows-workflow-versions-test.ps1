# SPDX-License-Identifier: MIT
# Input-driven Windows UI test for the build VM, the workflow's second part
# (tools/ui-windows-workflow-test.ps1 has the first): a saved design's
# versions, prints and remote.
#   8. Version history (P12d, mitcad#89): the saved design opened with a
#      change, Save to Project makes its folder a Local project (the picker's New
#      Project with the folder offered; the author typed there, as git's
#      configuration is the test's own, without a user): the design as
#      saved is the first version, the open one the second; Ctrl+S records
#      a third; git's log has them where git is installed.
#   9. Version History (P12e, Ctrl+Shift+H): the three versions with what
#      each changed, compared; Restore of the second (the changed one)
#      records it as a fourth version and opens it.
#  10. 3D Print (mitcad#13, its panel mitcad#234) to a fake slicer (a
#      PowerShell script that writes its arguments): the body highlighted
#      in the panel, sent as an STL file, then as a 3MF file (the format
#      chosen with the wheel; one object, the part named after the body,
#      closed, of the body's volume), each in one start; the folder holds
#      only the last send.
#  11. Cloud project (P12 remote, mitcad#89, where git is installed):
#      Project Settings shares the project to a bare repository in a folder
#      (its path typed into the Cloud section's address) and sends the
#      versions; opened again with a change, the remote is checked, Ctrl+S
#      records a version and sends it at once; Sync (Ctrl+Alt+Y) finds the
#      project up to date.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-workflow-versions-test.ps1 [-App build\dev\mitcad.exe] [-Out dir] [-QtBin dir]
param(
  [string]$App = (Join-Path $PSScriptRoot '..\build\dev\mitcad.exe'),
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-workflow-versions'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-workflow-lib.ps1')

Write-Host '--- Version history: the folder made a project, two saves, two versions'
Own-Projects
# The design ui-windows-workflow-test.ps1 draws and saves: a 40 x 25 x 20 mm
# block (its height the parameter d3), the top face's edges rounded by 2 mm;
# beside it a STEP file and a web page, as its exports leave them.
$project = Join-Path $work 'block.mitcad'
$blockScript = Join-Path $script:UiOut 'block.json'
Set-Content -Encoding ascii $blockScript (@'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 25},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "RECT"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "fillet", "body": "F2.b0", "radius": 2, "edges": [
    "E{F2:end(RECT)|F2:side(c1[c4,c2])}", "E{F2:end(RECT)|F2:side(c2[c1,c3])}",
    "E{F2:end(RECT)|F2:side(c3[c2,c4])}", "E{F2:end(RECT)|F2:side(c4[c3,c1])}"]}},
  {"expect": {"feature": "Fillet1", "status": "ok"}}
]
'@ -creplace 'RECT', 'r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}')
$cli = Find-Cli
$made = & $cli run $blockScript --save $project
if ($LASTEXITCODE -ne 0 -or -not (Test-Path $project)) { Ui-Fail "mitcad-cli: $($made -join ' / ')" }
foreach ($export in 'block.step', 'block.html') { Set-Content -Encoding ascii (Join-Path $work $export) 'an export' }
# Its volume: four edges of 2 * 40 + 2 * 25 mm lose (1 - pi/4) r^2 each per
# length; where two meet, the removed corners overlap by r^3 (5/3 - pi/2).
$r = 2.0
$filleted = 20000 - (1 - [Math]::PI / 4) * $r * $r * 130 + 4 * [Math]::Pow($r, 3) * (5.0 / 3 - [Math]::PI / 2)
Ui-StartApp 'versions' @('--open', $project, '--set', 'd3=25')
Ui-ExpectLog "Opened $workLogged/block.mitcad" 'the saved design opened, changed'
Ui-ExpectLog 'Version status: none' 'outside projects: no version history'
Ui-ExpectLog 'Project indicator: not in a project' 'the indicator says so'
Ui-Mark
Ui-Step 'save to project (F12)'          { Ui-Key 'F12' }
Ui-ExpectNew 'Project picker Save to Project: a place, reading the projects' 'the project picker'
Ui-Step 'a new project (Alt+P)'          { Ui-FocusDialog '^Save to Project$'; Ui-Key 'alt+p' }
Ui-ExpectNew "New Project dialog: $workLogged" "the design's own folder offered"
Ui-ExpectNew "New Project dialog: folder ${workLogged}: designs" 'a folder of designs'
# git has no user and Mitcad no default author: the author's fields are
# empty, and the name has the focus.
Ui-FocusDialog '^Save to Project$'
Ui-Step 'type the name'                  { Ui-Type 'Windows Tester' }
Ui-Step 'the email (Tab)'                { Ui-Key 'Tab' }
Ui-Step 'type the email'                 { Ui-Type 'windows@example.invalid' }
Ui-Step 'create (Enter)'                 { Ui-Key 'Return' }
Ui-FocusMain
Ui-ExpectNew "New Project: created ${workLogged}: version " 'the folder is a Local project' 20
Ui-ExpectNew 'Version author: Windows Tester <windows@example.invalid> (git)' "the project's author"
Ui-ExpectNew 'Version recorded: block.mitcad ' 'the open design is the second version' 20
Ui-ExpectNew 'Version status: files, main, v2' 'the first version is the design as saved'
Ui-ExpectNew 'Project indicator: files, local, v2' 'the indicator shows it'
Ui-ExpectNew 'Version preview saved: ' "the version's preview"
if (@(Get-ChildItem $script:UiThumbnails -Filter '*.png' -ErrorAction SilentlyContinue).Count -ne 1) {
  Ui-Fail "no preview in $($script:UiThumbnails)"
}
Write-Host "ok   the preview is in the test's own folder"
Ui-Mark
Ui-Step 'undo the change of d3 (Ctrl+Z)' { Ui-Key 'ctrl+z' }
Ui-Step 'save (Ctrl+S)'                  { Ui-Key 'ctrl+s' }
Ui-ExpectNew 'Version recorded: block.mitcad ' 'Ctrl+S recorded the third version'
Ui-ExpectNew 'Version status: files, main, v3' 'three versions of the design'
$git = Get-Command git -ErrorAction SilentlyContinue
if ($git) {
  $log = & $git.Source -C $work log --format='%s|%an|%ae' 2>&1
  $expected = @('Save block.mitcad: Undo Change d3|Windows Tester|windows@example.invalid',
                'Save block.mitcad: Change d3|Windows Tester|windows@example.invalid',
                'Create project files|Windows Tester|windows@example.invalid')
  if (($log -join "`n") -ne ($expected -join "`n")) { Ui-Fail "git log: $($log -join ' / ')" }
  Write-Host "ok   git's log has the three versions"
  $status = & $git.Source -C $work status --porcelain 2>&1
  # The STEP and web page files of the exports are the user's, not a version's.
  if (($status -join "`n") -ne "?? block.html`n?? block.step") { Ui-Fail "git status: $($status -join ' / ')" }
  Write-Host 'ok   git status shows only the file Mitcad does not record'
} else {
  Write-Host 'note: git is not installed; the versions are checked through the log only'
}

Write-Host '--- Version History: the three versions compared, the second restored'
Ui-Mark
Ui-Step 'version history (Ctrl+Shift+H)' { Ui-Key 'ctrl+shift+h' }
Ui-ExpectNew 'Version History: 3 versions of block.mitcad: v3 ' 'the three versions, newest first'
Ui-ExpectNew 'Version History changes: v3 d3 25 mm -> 20 mm' 'what the third version changed'
Ui-ExpectNew 'Version History selected v3 (' 'the latest selected'
Ui-ExpectNew 'Version History compare v3 with v2: ' 'compared with the second'
Ui-ExpectNew 'd3 (Extrude1 distance): 25 mm -> 20 mm' 'the change of d3'
Ui-FocusDialog '^Version History - block\.mitcad$'
Ui-Mark
Ui-Step 'the second version (Down)'      { Ui-Key 'Down' }
Ui-ExpectNew 'Version History selected v2 (' 'v2 selected'
Ui-Step 'restore (Alt+R)'                { Ui-Key 'alt+r' }
Ui-ExpectNew 'Restore dialog: v2 (' 'asked'
Ui-Step 'restore (Enter)'                { Ui-FocusDialog '^Restore Version$'; Ui-Key 'Return' }
Ui-FocusMain
Ui-ExpectNew 'Version restored: block.mitcad v2 (' 'the second version restored as a new one'
Ui-ExpectNew "Opened $workLogged/block.mitcad" 'the restored design opened'
Ui-ExpectNew 'Version status: files, main, v4' 'four versions of the design'
if ($git) {
  $log = & $git.Source -C $work log -1 --format='%s|%an' 2>&1
  if ($log -notmatch '^Restore v2 of block\.mitcad \([0-9a-f]{7}\)\|Windows Tester$') { Ui-Fail "git log: $log" }
  Write-Host "ok   git's log has the restore"
}

Write-Host '--- 3D Print to a fake slicer'
$printFolder = [IO.Path]::GetFullPath((Join-Path $printTemp 'mitcad-print\block'))
Ui-Mark
Ui-Step '3D print (Shift+F9)'            { Ui-Key 'shift+F9' }
Ui-ExpectNew '3D Print panel: 1 visible: Body1; format stl, refinement high, slicer Fake slicer' 'the panel: the visible body, STL, High, the slicer of the settings'
Ui-ExpectNew 'View body highlights: F' 'the body to send highlighted'
Ui-Step 'send (Enter)'                   { Ui-Key 'Return' }
Ui-ExpectNew '3D Print: 1 bodies as stl (high) to ' 'the body written as STL'
Ui-ExpectNew '3D Print: started ' 'the slicer started with it'
$stl = Join-Path $printFolder 'Body1.stl'
$got = @(Slicer-Arguments)
if ($got.Count -ne 1 -or $got[0] -ne $stl) { Ui-Fail "the slicer's arguments: $($got -join ' | ')" }
if (-not (Test-Path $stl) -or (Get-Item $stl).Length -lt 684) { Ui-Fail "no STL file $stl" }
Write-Host 'ok   one start with the STL file'
Remove-Item -Force $slicerArgs
Ui-Mark
Ui-Step '3D print (Shift+F9)'            { Ui-Key 'shift+F9' }
Ui-ExpectNew '3D Print panel: 1 visible: Body1; format stl' 'the panel, STL remembered'
Ui-ExpectNew 'Panel Send to Slicer input format at ' 'the panel laid out'
Ui-Step 'format 3MF (wheel)'             { Ui-WheelLogged 'Panel Send to Slicer input format' -1 }
Ui-ExpectNew 'Send to Slicer: Format = 3MF' 'the format 3MF chosen'
Ui-Step 'send (Enter)'                   { Ui-Key 'Return' }
Ui-ExpectNew '3D Print: 1 bodies as 3mf (high) to ' 'the body written as 3MF'
$threeMf = Join-Path $printFolder 'block.3mf'
$got = @(Slicer-Arguments)
if ($got.Count -ne 1 -or $got[0] -ne $threeMf) { Ui-Fail "the slicer's arguments: $($got -join ' | ')" }
$left = @(Get-ChildItem $printFolder | ForEach-Object { $_.Name })
if (($left -join ',') -ne 'block.3mf') { Ui-Fail "the folder was not emptied: $($left -join ', ')" }
Write-Host 'ok   one start with the 3MF file; the STL file of the last send is gone'
# Remembered: ui-windows-workflow-print-test.ps1 starts with this setting.
if (-not (Select-String -Quiet -Pattern '^format=3mf$' -Path (Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'))) {
  Ui-Fail 'the format 3MF is not in the settings'
}
Write-Host 'ok   3MF in the settings'
Add-Type -AssemblyName System.IO.Compression.FileSystem
$zip = [IO.Compression.ZipFile]::OpenRead($threeMf)
try {
  $reader = New-Object IO.StreamReader ($zip.GetEntry('3D/3dmodel.model').Open())
  [xml]$model = $reader.ReadToEnd()
  $reader.Dispose()
} finally { $zip.Dispose() }
$ns = New-Object Xml.XmlNamespaceManager $model.NameTable
$ns.AddNamespace('m', 'http://schemas.microsoft.com/3dmanufacturing/core/2015/02')
$items = $model.SelectNodes('/m:model/m:build/m:item', $ns)
$assembly = $items[0].GetAttribute('objectid')
$parts = $model.SelectNodes("/m:model/m:resources/m:object[@id='$assembly']/m:components/m:component", $ns)
if ($items.Count -ne 1 -or $parts.Count -ne 1) { Ui-Fail "3MF: $($items.Count) build items, $($parts.Count) components" }
$part = $model.SelectSingleNode("/m:model/m:resources/m:object[@id='$($parts[0].GetAttribute('objectid'))']", $ns)
if ($part.GetAttribute('name') -ne 'Body1') { Ui-Fail "3MF: the part is named '$($part.GetAttribute('name'))'" }
$vertices = @($part.SelectNodes('m:mesh/m:vertices/m:vertex', $ns) | ForEach-Object {
  , @(foreach ($axis in 'x', 'y', 'z') { [double]::Parse($_.GetAttribute($axis), $invariant) }) })
$edges = @{}
$six = 0.0
foreach ($t in $part.SelectNodes('m:mesh/m:triangles/m:triangle', $ns)) {
  $v = @(foreach ($corner in 'v1', 'v2', 'v3') { [int]$t.GetAttribute($corner) })
  $a = $vertices[$v[0]]; $b = $vertices[$v[1]]; $c = $vertices[$v[2]]
  $six += $a[0] * ($b[1] * $c[2] - $b[2] * $c[1]) - $a[1] * ($b[0] * $c[2] - $b[2] * $c[0]) + $a[2] * ($b[0] * $c[1] - $b[1] * $c[0])
  for ($k = 0; $k -lt 3; $k++) { $edges["$($v[$k])-$($v[($k + 1) % 3])"] += 1 }
}
foreach ($edge in $edges.Keys) {
  $ends = $edge -split '-'
  if ($edges[$edge] -ne 1 -or $edges["$($ends[1])-$($ends[0])"] -ne 1) { Ui-Fail "3MF: the mesh is not closed at $edge" }
}
$meshed = $six / 6
# The restored second version's body: the filleted block extruded 25 mm
# instead of 20 (d3), 40 x 25 x 5 mm more.
$body = $filleted + 40 * 25 * 5
if ([Math]::Abs($meshed - $body) -gt 1e-3 * $body) { Ui-Fail "3MF: mesh volume $meshed, the body's $body" }
Write-Host "ok   one object, its part Body1 closed, $([Math]::Round($meshed, 3)) mm3 of $body"

Write-Host '--- Cloud project: shared in Project Settings, a saved version sent, sync'
if ($git) {
  $remote = Join-Path $script:UiOut 'remote.git'
  $remoteLogged = $remote -replace '\\', '/'
  Remove-Item -Recurse -Force $remote -ErrorAction SilentlyContinue
  & $git.Source init -q --bare $remote 2>&1 | Out-Null
  # The project's branch is the remote's main.
  function Expect-Sent([string]$Description) {
    $mine = & $git.Source -C $work rev-parse HEAD 2>&1
    $theirs = & $git.Source --git-dir=$remote rev-parse main 2>&1
    if ("$mine" -ne "$theirs") { Ui-Fail "${Description}: the remote has $theirs, the project $mine" }
    Write-Host "ok   $Description"
  }
  Ui-Mark
  Ui-Step 'project settings (Shift+F11)'   { Ui-Key 'shift+F11' }
  Ui-ExpectNew 'Project Settings dialog: files, local; ' 'Project Settings of the Local project'
  Ui-FocusDialog '^Project Settings - files$'
  Ui-Step 'git (Alt+G)'                    { Ui-Key 'alt+g' }
  Ui-ExpectNew 'Project Settings: storage cloud (share)' 'the Cloud section'
  Ui-Step 'the address (Alt+E)'            { Ui-Key 'alt+e' }
  Ui-Step 'type the address'               { Ui-Key 'ctrl+a'; Ui-Type $remote }
  Ui-ExpectNew "Cloud check ${remoteLogged}: " 'the address checked' 30
  Ui-Step 'share (Alt+S)'                  { Ui-Key 'alt+s' }
  Ui-ExpectNew "Project Settings: shared files to ${remoteLogged}: versions sent" 'shared, the versions sent' 30
  Ui-Step 'close (Esc)'                    { Ui-Key 'Escape' }
  Ui-FocusMain
  Ui-ExpectNew 'Remote status: synced' 'synced' 30
  Ui-ExpectNew 'Project indicator: files, cloud, synced' 'the indicator: Cloud, synced' 30
  Ui-ExpectNew 'Edit lock taken: block.mitcad' 'the design of the Cloud project has its edit lock (mitcad#89)' 30
  Expect-Sent 'the remote has the versions'
  # Killed, the session leaves its edit lock on the remote: the same author
  # in the next session is asked, and takes it over.
  Ui-StartApp 'remote' @('--open', $project, '--set', 'd3=30')
  Ui-ExpectLog 'Edit lock dialog: You have this design open elsewhere' 'the killed session still holds the lock' 30
  Ui-FocusDialog '^Edit Lock$'
  Ui-Step 'take over (Alt+T)'              { Ui-Key 'alt+t' }
  Ui-FocusMain
  Ui-ExpectLog 'Edit lock taken: block.mitcad from ' 'taken over' 30
  Ui-ExpectLog 'Read-only: off' 'editable again' 30
  Ui-ExpectLog 'Remote check: ahead 0, behind 0' 'the remote checked at opening' 30
  Ui-Mark
  Ui-Step 'save (Ctrl+S)'                  { Ui-Key 'ctrl+s' }
  Ui-ExpectNew 'Version recorded: block.mitcad ' 'a version'
  Ui-ExpectNew 'Remote push: sent 1 version(s) to origin/main' 'sent at once' 30
  Ui-ExpectNew 'Remote status: synced' 'synced again' 30
  Expect-Sent 'the remote has the new version'
  Ui-Mark
  Ui-Step 'sync (Ctrl+Alt+Y)'              { Ui-Key 'ctrl+alt+y' }
  Ui-ExpectNew 'Sync done: Up to date with origin/main.' 'Sync: up to date' 30
} else {
  Write-Host 'note: git is not installed; no remote repository'
}

Ui-Finish 'UI Windows workflow test (versions)'
