# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverSketch.cpp tools/cli
# check-all sources: core/model/src/drawing core/model-leaves/src/drawing core/model/src/file core/model-leaves/src/file core/model-drawing/src
# check-all sources: tools/ui-scripts/drafting-sheet-upgrade.mitcad-ui tools/ui-scripts/drafting-sheet-upgrade.json
# A sheet of before looks the same after the upgrade (mitcad#4734) in the
# build VM: mitcad-cli makes Drawing1 with two blank A3 sheets, a thick
# line and a dashed arc drawn now on Sheet2
# (tools/ui-scripts/drafting-sheet-upgrade.json); this script writes the
# same into Sheet1 as a design of before kept them (the sheet's `sketch`:
# lines and arcs were a sheet's only items of its own; its texts were
# notes and hatches were a view's). The app opens the design, which moves
# them into the paper space, and the steps
# tools/ui-scripts/drafting-sheet-upgrade.mitcad-ui take both sheets'
# pictures and check in each the line's and the arc's ink where they lie
# and paper beside them (expect-sheet-ink); this script then compares the
# two pictures, which must be the same.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-drafting-sheet-upgrade-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-drafting-sheet-upgrade'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
$work = Join-Path $script:UiOut 'files'
New-Item -ItemType Directory -Force $work | Out-Null
$now = Join-Path $work 'now.mitcad'
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/drafting-sheet-upgrade.json') --save $now
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the design was not made' }

# Sheet1 as a design of before kept its items: the sheet's `sketch`,
# written after its name (the first sheet named Sheet1 in the file).
$text = [IO.File]::ReadAllText($now)
$sketch = '"sketch": [' +
  '{"type": "line", "id": 1, "from": [20.0, 20.0], "to": [60.0, 20.0], "pen": "thick"}, ' +
  '{"type": "arc", "id": 2, "center": [65.0, 110.0], "radius": 10.0, "start": 0.0, ' +
  '"end": 1.5707963267948966, "pen": "hidden"}],'
$first = [regex]::new('("name":\s*"Sheet1",)')
if (-not $first.IsMatch($text)) { Ui-Fail 'no sheet named Sheet1 in the design file' }
$old = Join-Path $work 'before.mitcad'
[IO.File]::WriteAllText($old, $first.Replace($text, ('$1 ' + $sketch), 1))

$env:MITCAD_TEST_WORK = $work
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/drafting-sheet-upgrade.mitcad-ui'
Ui-StartApp 'drafting-sheet-upgrade' @('--ui=qt', '--no-mcp', '--open', $old)
$null = $script:UiProcess.Handle
if (-not $script:UiProcess.WaitForExit(120000)) { Ui-Fail 'sheet upgrade driver timed out' }
$exitCode = $script:UiProcess.ExitCode
if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
  Ui-Fail "sheet upgrade driver failed (exit code $exitCode)"
}
Ui-ExpectLog 'Drawing opened: D1 Drawing1, sheet 1 of 2' 'the design of before opened'
Ui-ExpectLog 'TestDriver: sheet ink sheet-upgraded.png: ' 'the upgraded sheet''s line and arc drawn where they lie'
Ui-ExpectLog 'TestDriver: sheet ink sheet-now.png: ' 'the line and the arc drawn now where they lie'
Ui-ExpectLog 'TestDriver: done' 'both sheets drawn and their pictures taken'
Ui-StopApp

# The two pictures: the same size, and no pixel apart by more than a
# rounding of the antialiasing.
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
public static class SheetPictures {
    static byte[] Pixels(string path, out int w, out int h, out int stride) {
        using (Bitmap bitmap = new Bitmap(path)) {
            w = bitmap.Width;
            h = bitmap.Height;
            BitmapData data = bitmap.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadOnly,
                                              PixelFormat.Format24bppRgb);
            stride = data.Stride;
            byte[] px = new byte[stride * h];
            Marshal.Copy(data.Scan0, px, 0, px.Length);
            bitmap.UnlockBits(data);
            return px;
        }
    }
    // How many pixels differ by more than `tolerance` in a channel; -1
    // when the sizes differ.
    public static int Differing(string a, string b, int tolerance) {
        int wa, ha, sa, wb, hb, sb;
        byte[] pa = Pixels(a, out wa, out ha, out sa);
        byte[] pb = Pixels(b, out wb, out hb, out sb);
        if (wa != wb || ha != hb) return -1;
        int count = 0;
        for (int y = 0; y < ha; y++) {
            for (int x = 0; x < wa; x++) {
                int i = y * sa + x * 3;
                if (Math.Abs(pa[i] - pb[i]) > tolerance || Math.Abs(pa[i + 1] - pb[i + 1]) > tolerance ||
                    Math.Abs(pa[i + 2] - pb[i + 2]) > tolerance) count++;
            }
        }
        return count;
    }
}
'@
$upgraded = Join-Path $work 'sheet-upgraded.png'
$drawnNow = Join-Path $work 'sheet-now.png'
foreach ($picture in @($upgraded, $drawnNow)) {
  if (-not (Test-Path $picture)) { Ui-Fail "no picture $picture" }
}
$differing = [SheetPictures]::Differing($upgraded, $drawnNow, 8)
if ($differing -lt 0) { Ui-Fail 'the two sheets'' pictures are not of the same size' }
if ($differing -gt 0) { Ui-Fail "the sheet of before looks otherwise than the one drawn now: $differing pixels differ" }
Write-Host 'ok   the sheet of before looks the same as the one drawn now'
Write-Host 'PASS: drafting sheet upgrade'
