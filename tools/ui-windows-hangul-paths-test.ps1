# SPDX-License-Identifier: MIT
# check-all sources: app/files app/MainWindow.cpp app/framework/Dialogs.cpp app/framework/TestDriver.cpp
# check-all sources: app/drawings/DrawingWorkspace.cpp app/drawings/MainWindowDrawings.cpp app/view/AnnotationDialogs.cpp
# check-all sources: core/model-drawing/src/pdf.rs core/model-drawing/src/svg.rs core/model-drawing/src/dxf.rs tools/cli
# check-all sources: cmake/Utf8CodePage.cmake cmake/utf8-code-page.manifest
# check-all sources: tools/ui-scripts/hangul-paths.mitcad-ui tools/ui-scripts/hangul-paths.json
# check-all sources: tools/ui-scripts/hangul-paths-check.json
# A design whose folder and file are named in Hangul opened, edited, saved,
# saved under another Hangul name, exported and opened again (mitcad#4011)
# in the build VM, on its default system locale: a Korean Windows differs
# only in its ANSI code page (949), and a path that went through an ANSI
# API would lose its Hangul under any Western code page as well, so the
# VM's own locale is the stricter check. MitCad and mitcad-cli run with
# the UTF-8 code page of their manifests (cmake/Utf8CodePage.cmake).
# mitcad-cli makes tools/ui-scripts/hangul-paths.json (a block, Drawing1
# with a Hangul title and a note of Latin and Hangul) into a Hangul folder
# and file; MitCad opens it from the command line and runs the shared
# steps tools/ui-scripts/hangul-paths.mitcad-ui, as
# tools/ui-hangul-paths-test.sh does on Linux:
#   1. Drawing1 shows its kept Hangul title and note.
#   2. The note typed anew in Latin and Hangul in the Note dialog, the
#      title in the Sheet dialog.
#   3. The drawing exported as PDF, SVG and DXF, each under a Hangul name
#      typed in the file dialog.
#   4. Saved to its own file, then saved under another Hangul name typed in
#      the Save As dialog.
#   5. The copy closed; the first file opened again by its path typed in
#      the Open dialog, the typed title and note kept.
# Then both saved files are read back by mitcad-cli
# (tools/ui-scripts/hangul-paths-check.json), the exports are checked for
# the Hangul texts (the PDF in its Korean font with no character lost to
# '?', the SVG as typed, the DXF as \U+ escapes), and no file or folder
# under the test's folder has a name in another encoding.
#
# The UI tests' .ps1 files stay ASCII (tools/ui-windows-lib.ps1): the
# Hangul names and texts are written here as code points ({D55C}).
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-hangul-paths-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-hangul-paths'),
  [string]$QtBin = '')

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Ui-Init $App $Out $QtBin @{} -StepPause 0

# Unescaped 'text': the text with each {XXXX} (four hexadecimal digits)
# made the character of that code point.
function Unescaped([string]$Text) {
  return [regex]::Replace($Text, '\{([0-9A-F]{4})\}', {
      param($match) [string][char][Convert]::ToInt32($match.Groups[1].Value, 16) })
}

# The names as tools/ui-hangul-paths-test.sh has them.
$folderName = Unescaped '{D55C}{AE00} {D3F4}{B354}'
$designName = Unescaped '{BE0C}{B798}{D0B7} {B3C4}{BA74}.mitcad'
$copyName = Unescaped '{BE0C}{B798}{D0B7} {B3C4}{BA74} {C0AC}{BCF8}.mitcad'
$exportName = Unescaped '{BE0C}{B798}{D0B7} {B3C4}{BA74} {B0B4}{BCF4}{B0B4}{AE30}'
# The texts hangul-paths.mitcad-ui types.
$note = Unescaped 'M12 {BCFC}{D2B8} {CCB4}{ACB0} {D655}{C778}'
$title = Unescaped '{BE0C}{B798}{D0B7} {C870}{B9BD} Bracket'

# The system's ANSI code page, and whether the Hangul names survive it.
$ansi = [Text.Encoding]::Default
$roundTrip = $ansi.GetString($ansi.GetBytes($folderName + $designName))
if ($roundTrip -eq ($folderName + $designName)) {
  Write-Host "note the system's ANSI code page $($ansi.CodePage) holds Hangul: the check is weaker than on a Western locale"
} else {
  Write-Host "ok   the system's ANSI code page $($ansi.CodePage) has no Hangul: a path through an ANSI API would lose it"
}

$work = Join-Path $script:UiOut 'files'
Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
$folder = Join-Path $work $folderName
New-Item -ItemType Directory -Force -Path $folder | Out-Null
$design = Join-Path $folder $designName
$made = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/hangul-paths.json') --save $design
if ($LASTEXITCODE -ne 0) { Ui-Fail "mitcad-cli could not make the design: $($made -join ' / ')" }
if (-not (Test-Path -LiteralPath $design)) { Ui-Fail 'mitcad-cli did not save the design in the Hangul folder' }
Write-Host 'ok   the design saved in a folder and a file named in Hangul'

# Forward slashes, as the app writes paths and as the script types them.
$env:MITCAD_TEST_WORK = $script:UiOut -replace '\\', '/'
$env:HP_FOLDER = $folder -replace '\\', '/'
$env:HP_NAME = $designName
$env:HP_COPY = $copyName
$env:HP_EXPORT = $exportName
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/hangul-paths.mitcad-ui'

Ui-StartApp 'hangul-paths' @('--ui=qt', '--no-mcp', '--open', $design)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(240000)) { Ui-Fail 'the Hangul paths driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "the Hangul paths driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'TestDriver: done' 'opened, edited, exported, saved, saved as and opened again by Hangul paths'

$wanted = @(
  @($designName, 'the design'), @($copyName, 'the Save As copy'), @("$exportName.pdf", 'the PDF export'),
  @("$exportName.svg", 'the SVG export'), @("$exportName.dxf", 'the DXF export'))
foreach ($entry in $wanted) {
  $path = Join-Path $folder $entry[0]
  if (-not (Test-Path -LiteralPath $path) -or (Get-Item -LiteralPath $path).Length -eq 0) {
    Ui-Fail "$($entry[1]) is not in the Hangul folder under its Hangul name"
  }
}
# A name that went through another code page (UTF-8 read as an ANSI code
# page, or a replacement character) shows letters of U+0080 to U+00FF.
$mangled = Unescaped '[{0080}-{00FF}{FFFD}]'
$stray = @(Get-ChildItem -LiteralPath $work -Recurse -Force | Where-Object { $_.Name -match $mangled })
if ($stray.Count -gt 0) {
  Ui-Fail "a name written through another code page: $(($stray | ForEach-Object { $_.FullName }) -join ' / ')"
}
Write-Host 'ok   the design, its copy and the three exports in the Hangul folder, under their Hangul names'

foreach ($file in @($design, (Join-Path $folder $copyName))) {
  $checked = Ui-Run $Cli run (Join-Path $PSScriptRoot 'ui-scripts/hangul-paths-check.json') --open $file
  if ($LASTEXITCODE -ne 0) {
    Ui-Fail "a saved file does not have the title and the note typed: $($checked -join ' / ')"
  }
}
Write-Host 'ok   both saved files have the title and the note as typed'

# The PDF's bytes as Latin-1 text: its text runs are hex strings.
$pdf = [IO.File]::ReadAllText((Join-Path $folder "$exportName.pdf"), [Text.Encoding]::GetEncoding(28591))
# The note's two words and the title's in UTF-16, in the Korean font.
foreach ($run in @('<BCFCD2B8> Tj', '<D655C778> Tj', '<C870B9BD> Tj', '/Encoding /UniKS-UCS2-H')) {
  if (-not $pdf.Contains($run)) { Ui-Fail "the PDF lacks '$run'" }
}
if ($pdf.Contains('(?')) { Ui-Fail "the PDF wrote a character as '?'" }
Write-Host 'ok   the PDF writes the note''s and the title''s Hangul in its Korean font'

$svg = [IO.File]::ReadAllText((Join-Path $folder "$exportName.svg"), [Text.Encoding]::UTF8)
if (-not $svg.Contains($note)) { Ui-Fail 'the SVG lacks the note as typed' }
if (-not $svg.Contains($title)) { Ui-Fail 'the SVG lacks the title as typed' }
Write-Host 'ok   the SVG keeps the note and the title as typed'

$dxf = [IO.File]::ReadAllText((Join-Path $folder "$exportName.dxf"), [Text.Encoding]::GetEncoding(28591))
foreach ($text in @('\U+BCFC\U+D2B8', '\U+D655\U+C778')) {
  if (-not $dxf.Contains($text)) { Ui-Fail "the DXF lacks the note's Hangul ($text)" }
}
Write-Host 'ok   the DXF keeps the note''s Hangul'

Remove-Item Env:MITCAD_TEST_INPUT -ErrorAction SilentlyContinue
Ui-Finish 'UI Windows Hangul paths test'
