# SPDX-License-Identifier: MIT
# Shared helpers of the Windows UI tests that run mitcad.exe to its end and
# read its log and its screenshots: tools/ui-windows-test.ps1,
# ui-windows-open-store-test.ps1,
# ui-windows-crash-reports-test.ps1, ui-windows-rendered-view-test.ps1 and
# ui-windows-hide-above-test.ps1. Dot-source this file after the test's
# param block, whose $App, $Out and $QtBin it takes; it is not a script. (The
# input-driven tests use tools/ui-windows-lib.ps1.)
#
# mitcad.exe runs with Mesa's software OpenGL (llvmpipe, see
# tools/dev-env/setup-mesa-windows.ps1 and MITCAD_MESA_DIR). The app renders
# into an offscreen framebuffer and --screenshot reads it back, so this works
# over SSH, in session 0 without a desktop.
# Qt's DLLs are not copied next to the app; -QtBin defaults to the Qt of
# the build directory's CMakeCache.txt.
#
# A failed check is counted (Fail) and the test goes on; Finish-Shots ends it.

$ErrorActionPreference = 'Stop'
$App = (Resolve-Path $App).Path
New-Item -ItemType Directory -Force $Out | Out-Null
$Out = (Resolve-Path $Out).Path
$failures = 0

function Pass([string]$Message) { Write-Host "ok   $Message" }
function Fail([string]$Message) { Write-Host "FAIL: $Message"; $script:failures++ }

if (-not $QtBin) {
  $cache = Join-Path (Split-Path $App) 'CMakeCache.txt'
  $qtDir = if (Test-Path $cache) { Select-String -Path $cache -Pattern '^Qt6_DIR:PATH=(.*)' } else { $null }
  if ($qtDir) { $QtBin = Join-Path $qtDir.Matches[0].Groups[1].Value '..\..\..\bin' }
}
if (-not $QtBin -or -not (Test-Path (Join-Path $QtBin 'Qt6Core.dll'))) {
  Write-Host "FAIL: Qt's bin directory not found; pass -QtBin"
  exit 1
}
$env:Path = (Resolve-Path $QtBin).Path + ';' + $env:Path

if (-not (Test-Path (Join-Path (Split-Path $App) 'opengl32.dll'))) {
  Write-Host "FAIL: no opengl32.dll next to $App. Build Mesa (tools\dev-env\setup-mesa-windows.ps1)"
  Write-Host '      and configure with -DMITCAD_MESA_DIR=C:/dev/mesa/bin.'
  exit 1
}

# Pixel statistics of a screenshot. A "face" pixel lies inside a uniformly
# coloured area (thin grid lines and edges drop out) and is clearly darker
# than the light background; face pixels are grouped by brightness, and
# every group covering at least 1.5 % of the image counts as a face shade.
# The orientation cube in the upper right corner is left out.
Add-Type -AssemblyName System.Drawing
Add-Type -ReferencedAssemblies System.Drawing -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

public class Shade {
    public int Luma, Pixels, R, G, B;
}

public class ShotStats {
    public int Width, Height, Background, FacePixels;
    public List<Shade> Shades = new List<Shade>();
    public double Percent(int pixels) { return 100.0 * pixels / (Width * Height); }
}

public static class Shot {
    const int Bucket = 8;

    public static ShotStats Analyze(string path) {
        using (Bitmap bitmap = new Bitmap(path)) {
            int w = bitmap.Width, h = bitmap.Height;
            BitmapData data = bitmap.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadOnly,
                                              PixelFormat.Format24bppRgb);
            int stride = data.Stride;
            byte[] px = new byte[stride * h];
            Marshal.Copy(data.Scan0, px, 0, px.Length);
            bitmap.UnlockBits(data);

            ShotStats stats = new ShotStats();
            stats.Width = w;
            stats.Height = h;
            // The background is a vertical gradient: per row, the median
            // brightness of the rightmost pixels, which the fitted body
            // leaves free (grid lines are thin).
            int[] background = new int[h];
            for (int y = 0; y < h; y++) {
                List<int> edge = new List<int>();
                for (int x = Math.Max(0, w - 9); x < w; x++) edge.Add(Luma(px, stride, x, y));
                edge.Sort();
                background[y] = edge[edge.Count / 2];
            }
            int[] sorted = (int[])background.Clone();
            Array.Sort(sorted);
            stats.Background = sorted[h / 2];

            int cube = Math.Min(w, h) / 3;
            long[,] sums = new long[256 / Bucket + 1, 4];
            for (int y = 2; y < h - 2; y++) {
                for (int x = 2; x < w - 2; x++) {
                    if (x > w - cube && y < cube) continue;
                    if (!Uniform(px, stride, x, y)) continue;
                    int luma = Luma(px, stride, x, y);
                    if (luma > background[y] - 12) continue;
                    int i = y * stride + 3 * x;
                    int bucket = luma / Bucket;
                    sums[bucket, 0]++;
                    sums[bucket, 1] += px[i + 2];
                    sums[bucket, 2] += px[i + 1];
                    sums[bucket, 3] += px[i];
                    stats.FacePixels++;
                }
            }
            for (int bucket = sums.GetLength(0) - 1; bucket >= 0; bucket--) {
                long n = sums[bucket, 0];
                if (n * 1000 < 15L * w * h) continue;
                Shade shade = new Shade();
                shade.Luma = bucket * Bucket + Bucket / 2;
                shade.Pixels = (int)n;
                shade.R = (int)(sums[bucket, 1] / n);
                shade.G = (int)(sums[bucket, 2] / n);
                shade.B = (int)(sums[bucket, 3] / n);
                stats.Shades.Add(shade);
            }
            return stats;
        }
    }

    // The mean difference of two screenshots of the same size, per colour
    // channel (0-255), without the orientation cube's corner; -1 for
    // screenshots of different sizes.
    public static double MeanDifference(string pathA, string pathB) {
        byte[] a, b;
        int w, h, stride, wb, hb, strideB;
        Pixels(pathA, out a, out w, out h, out stride);
        Pixels(pathB, out b, out wb, out hb, out strideB);
        if (wb != w || hb != h) return -1;
        int cube = Math.Min(w, h) / 3;
        long sum = 0, count = 0;
        for (int y = 0; y < h; y++) {
            for (int x = 0; x < w; x++) {
                if (x > w - cube && y < cube) continue;
                int i = y * stride + 3 * x;
                for (int k = 0; k < 3; k++) sum += Math.Abs(a[i + k] - b[i + k]);
                count += 3;
            }
        }
        return count == 0 ? -1 : (double)sum / count;
    }

    static void Pixels(string path, out byte[] px, out int w, out int h, out int stride) {
        using (Bitmap bitmap = new Bitmap(path)) {
            w = bitmap.Width;
            h = bitmap.Height;
            BitmapData data = bitmap.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadOnly,
                                              PixelFormat.Format24bppRgb);
            stride = data.Stride;
            px = new byte[stride * h];
            Marshal.Copy(data.Scan0, px, 0, px.Length);
            bitmap.UnlockBits(data);
        }
    }

    static int Luma(byte[] px, int stride, int x, int y) {
        int i = y * stride + 3 * x;
        return (px[i + 2] * 299 + px[i + 1] * 587 + px[i] * 114) / 1000;
    }

    static bool Uniform(byte[] px, int stride, int x, int y) {
        int c = y * stride + 3 * x;
        int[] offsets = { -2 * 3, 2 * 3, -2 * stride, 2 * stride };
        foreach (int offset in offsets) {
            for (int k = 0; k < 3; k++) {
                if (Math.Abs(px[c + k] - px[c + offset + k]) > 4) return false;
            }
        }
        return true;
    }
}
'@

# Invoke-Mitcad name arguments...: runs the app until it exits and returns
# its log (Qt messages go to stderr with QT_FORCE_STDERR_LOGGING), in the
# Docked layout unless the arguments choose one (--chrome; Floating is the
# default since mitcad#429). With -Crash the app is to crash instead of
# exiting.
function Invoke-Mitcad([string]$Name, [string[]]$Arguments, [hashtable]$Environment = @{}, [switch]$Crash) {
  $info = New-Object System.Diagnostics.ProcessStartInfo $App
  if (-not ($Arguments | Where-Object { $_ -like '--chrome*' })) { $Arguments = @('--chrome=docked') + $Arguments }
  $info.Arguments = ($Arguments | ForEach-Object { '"' + $_ + '"' }) -join ' '
  $info.UseShellExecute = $false
  $info.RedirectStandardOutput = $true
  $info.RedirectStandardError = $true
  $info.EnvironmentVariables['QT_FORCE_STDERR_LOGGING'] = '1'
  # Autosave's recovery folder of the test's own, not the user's.
  $info.EnvironmentVariables['MITCAD_AUTOSAVE_DIR'] = Join-Path $Out 'autosave'
  # Crash reports of the test's own (mitcad#62): none offered from the user's.
  $info.EnvironmentVariables['MITCAD_CRASH_DIR'] = Join-Path $Out 'crashes'
  # Session logs and component libraries of the test's own (mitcad#7812): its
  # logs in the user's folder would push the user's own out.
  $info.EnvironmentVariables['MITCAD_DEBUG_LOG_DIR'] = Join-Path $Out 'session-logs'
  $info.EnvironmentVariables['MITCAD_LIBRARIES_DIR'] = Join-Path $Out 'libraries'
  # The store of computed results (P7d) off, unless the run turns it on.
  $info.EnvironmentVariables['MITCAD_RESULT_STORE'] = 'off'
  # No update checks (mitcad#9): the tests make no network requests.
  $info.EnvironmentVariables['MITCAD_NO_UPDATE_CHECK'] = '1'
  # Panels start from their defaults, not remembered values (mitcad#1028).
  $info.EnvironmentVariables['MITCAD_REMEMBER_PANEL_VALUES'] = '0'
  $info.EnvironmentVariables['MITCAD_REMEMBER_DESIGN_FOLDS'] = '0'
  # An empty design at the start, not the Start tab (mitcad#1258).
  $info.EnvironmentVariables['MITCAD_START_PAGE'] = '0'
  foreach ($variable in $Environment.GetEnumerator()) {
    $info.EnvironmentVariables[$variable.Key] = $variable.Value
  }
  $process = [System.Diagnostics.Process]::Start($info)
  $stdout = $process.StandardOutput.ReadToEndAsync()
  $stderr = $process.StandardError.ReadToEndAsync()
  if (-not $process.WaitForExit(120000)) {
    $process.Kill()
    Fail "${Name}: Mitcad did not exit within 120 s"
  }
  $process.WaitForExit()
  $log = $stdout.Result + $stderr.Result
  Set-Content -Encoding utf8 (Join-Path $Out "$Name.log") $log
  if ($Crash) {
    if ($process.ExitCode -eq 0) { Fail "${Name}: Mitcad exited instead of crashing"; Write-Host $log }
  } elseif ($process.ExitCode -ne 0) { Fail "${Name}: exit code $($process.ExitCode)"; Write-Host $log }
  return $log
}

function Expect-Log([string]$Log, [string]$Pattern, [string]$Description) {
  if ($Log -match $Pattern) { Pass $Description } else { Fail "${Description}: '$Pattern' not in the log" }
}

# Check-Shot name: checks a screenshot for the body and returns its stats.
function Check-Shot([string]$Name) {
  $path = Join-Path $Out "$Name.png"
  if (-not (Test-Path $path)) { Fail "${Name}: no screenshot"; return $null }
  $stats = [Shot]::Analyze($path)
  $shades = ($stats.Shades | ForEach-Object {
    '{0} rgb({1},{2},{3}) {4:0.0}%' -f $_.Luma, $_.R, $_.G, $_.B, $stats.Percent($_.Pixels) }) -join ', '
  Write-Host ("     {0}: {1}x{2}, background {3}, faces {4:0.0}%: {5}" -f $Name, $stats.Width,
    $stats.Height, $stats.Background, $stats.Percent($stats.FacePixels), $shades)
  if ($stats.Width -lt 300 -or $stats.Height -lt 200) { Fail "${Name}: image too small" }
  elseif ($stats.Background -lt 200) { Fail "${Name}: background is not the light gradient" }
  elseif ($stats.Percent($stats.FacePixels) -lt 20) { Fail "${Name}: no body in the image" }
  elseif ($stats.Shades.Count -lt 2) { Fail "${Name}: fewer than two lit faces" }
  elseif ($stats.Shades | Where-Object { $_.B -lt $_.R -or $_.B - $_.R -gt 40 }) {
    Fail "${Name}: faces are not the bluish grey body colour"
  } else { Pass "${Name}: body drawn with $($stats.Shades.Count) face shades" }
  return $stats
}

# Find-Cli: the build's mitcad-cli.exe, $null when there is none.
function Find-Cli {
  return @('mitcad-cli.exe', '..\tools\cli\mitcad-cli.exe', 'tools\cli\mitcad-cli.exe') |
    ForEach-Object { Join-Path (Split-Path $App) $_ } | Where-Object { Test-Path $_ } | Select-Object -First 1
}

# Finish-Shots name: the test's result, as its exit code.
function Finish-Shots([string]$Name) {
  Write-Host "Screenshots and logs: $Out"
  if ($script:failures -gt 0) { Write-Host "FAIL: $Name ($script:failures failures)"; exit 1 }
  Write-Host "PASS: $Name"
  exit 0
}
