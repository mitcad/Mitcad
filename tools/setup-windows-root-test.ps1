# SPDX-License-Identifier: MIT
# tools\dev-env\setup-windows.ps1 and setup-ccache-windows.ps1 (mitcad#7301):
# where they put things. The scripts run whole, from a copy, on a drive of
# their own (subst) while %TEMP% stays on its drive, as on the reporter's
# machine: Move-Item moves no folder from one drive to another, and the
# folder that is to hold ccache is not there.
#   - ccache alone: a missing parent folder, a cache folder of its own, a
#     second run, and a second folder that must win on the PATH, moved there
#     while a program of it is held open for a moment (mitcad#7619);
#   - the setup without options: everything under the default root, the
#     caches where they were;
#   - -Root and -Repo, with and without a trailing separator, twice: all of
#     it under the root, nothing under the default one, the caches, the
#     user's variables, the render libraries' options, the preset, and a
#     preset that is there is kept;
#   - -Root alone (the checkout is under it), and no -Root with VCPKG_ROOT,
#     QT_ROOT_DIR and MITCAD_RENDER_DEPS in the environment.
# Nothing of the machine changes and nothing is downloaded: in the copies
# [Environment] (the machine's and the user's variables) is a stand-in that
# keeps them in files and C:\dev is a folder of the test's drive; winget,
# git, rustup, py and the downloads are stand-ins too. The ctest
# repo.setup_windows_root on Windows. -Child is the test's own use.
param([string]$Child = '')
$ErrorActionPreference = 'Stop'

if ($Child) {
  # One run of a copied script, with the stand-ins. They are this script's
  # functions, which the script it calls sees before any cmdlet or program.
  $state = $env:SETUP_TEST_STATE
  Add-Type -TypeDefinition @'
using System;
using System.IO;
using System.Threading;
public static class SetupTestEnvironment {
  // Keeps a file open for some seconds, as a virus scanner does.
  public static void Hold(string path, int seconds) {
    FileStream held = new FileStream(path, FileMode.Open, FileAccess.Read, FileShare.Read);
    Thread thread = new Thread(delegate() { Thread.Sleep(1000 * seconds); held.Dispose(); });
    thread.IsBackground = true;
    thread.Start();
  }
  static string File(string name, string scope) {
    return Path.Combine(Environment.GetEnvironmentVariable("SETUP_TEST_STATE"), scope + "-" + name + ".txt");
  }
  public static string GetEnvironmentVariable(string name, string scope) {
    string file = File(name, scope);
    return System.IO.File.Exists(file) ? System.IO.File.ReadAllText(file) : null;
  }
  public static void SetEnvironmentVariable(string name, string value, string scope) {
    System.IO.File.WriteAllText(File(name, scope), value);
  }
}
'@
  function Write-Call([string]$Text) { Add-Content -Path (Join-Path $state 'calls.log') -Value $Text }
  function winget { $global:LASTEXITCODE = 0 }
  function cmd { $global:LASTEXITCODE = 0 }
  function rustc { $global:LASTEXITCODE = 0 }
  function Get-Service { }
  function git {
    Write-Call "git $args"
    if ($args[0] -eq 'clone') {
      New-Item -ItemType Directory -Force (Join-Path $args[-1] '.git') | Out-Null
      Set-Content -Encoding ascii (Join-Path $args[-1] 'bootstrap-vcpkg.bat') '@exit /b 0'
    }
    $global:LASTEXITCODE = 0
  }
  function py {
    $scripts = Join-Path $args[-1] 'Scripts'
    New-Item -ItemType Directory -Force $scripts | Out-Null
    foreach ($name in 'pip.exe', 'aqt.exe') { Copy-Item $env:SETUP_TEST_TOOL (Join-Path $scripts $name) }
    $global:LASTEXITCODE = 0
  }
  # fetch-cef.ps1, the one script the setup starts so.
  function powershell {
    $global:LASTEXITCODE = 0
    Join-Path $args[-1] 'distribution'
  }
  function Invoke-WebRequest([switch]$UseBasicParsing, [string]$Uri, [string]$OutFile) {
    Write-Call "download $Uri"
    Set-Content -Encoding ascii $OutFile 'an archive'
  }
  function Get-FileHash([string]$Algorithm, [string]$Path) { [pscustomobject]@{ Hash = $env:SETUP_TEST_SHA256 } }
  function Expand-Archive([string]$Path, [string]$DestinationPath) {
    $folder = Join-Path $DestinationPath ([IO.Path]::GetFileNameWithoutExtension($Path))
    New-Item -ItemType Directory -Force $folder | Out-Null
    Copy-Item $env:SETUP_TEST_TOOL (Join-Path $folder 'ccache.exe')
    if ($env:SETUP_TEST_HOLD) { [SetupTestEnvironment]::Hold((Join-Path $folder 'ccache.exe'), [int]$env:SETUP_TEST_HOLD) }
  }
  $arguments = @{}
  foreach ($line in Get-Content (Join-Path $state 'arguments.txt')) {
    $name, $value = $line -split '=', 2
    $arguments[$name] = $value
  }
  try { & $Child @arguments } catch {
    # On one line, for the check's own (Invoke-Copy).
    "ERROR: $("$_" -replace '\s+', ' ') ($([IO.Path]::GetFileName("$($_.InvocationInfo.ScriptName)")):$($_.InvocationInfo.ScriptLineNumber))"
    exit 1
  }
  exit 0
}

$failures = 0
function Test-That([string]$What, [bool]$Holds, [string]$Seen = '') {
  if ($Holds) { Write-Host "ok   $What"; return }
  Write-Host "FAIL: ${What}: $Seen"
  $script:failures++
}
function Test-Equal([string]$What, [string]$Seen, [string]$Expected) {
  Test-That $What ($Seen -eq $Expected) "'$Seen', not '$Expected'"
}

$devEnv = Join-Path $PSScriptRoot 'dev-env'
. (Join-Path $devEnv 'setup-windows-lib.ps1')
$scripts = 'setup-windows.ps1', 'setup-ccache-windows.ps1', 'setup-windows-lib.ps1'
foreach ($name in $scripts + 'build-cycles.ps1') {
  $errors = $null
  [Management.Automation.Language.Parser]::ParseFile((Join-Path $devEnv $name), [ref]$null, [ref]$errors) | Out-Null
  Test-That "$name parses" ($errors.Count -eq 0) "$errors"
}

$work = Join-Path ([IO.Path]::GetTempPath()) ('mitcad-setup-root-' + [guid]::NewGuid().ToString('N'))
$checkout = Join-Path $work 'checkout'
$copies = Join-Path $checkout 'tools\dev-env'
New-Item -ItemType Directory -Force $copies, (Join-Path $work 'drive'), (Join-Path $work 'temp') | Out-Null
# A folder of the test's own, on %TEMP%'s drive.
$env:TEMP = $env:TMP = Join-Path $work 'temp'
$variables = 'VCPKG_ROOT', 'QT_ROOT_DIR', 'MITCAD_RENDER_DEPS', 'MITCAD_CEF_ROOT', 'VCPKG_DEFAULT_BINARY_CACHE', 'CCACHE_DIR',
             'VSINSTALLDIR', 'MITCAD_RENDER_CUDA', 'MITCAD_RENDER_HIP', 'MITCAD_RENDER_ONEAPI', 'SETUP_TEST_HOLD'
$drive = ''
try {
  $used = [IO.DriveInfo]::GetDrives() | ForEach-Object { $_.Name.Substring(0, 2) }
  foreach ($letter in 'T', 'U', 'V', 'W', 'X', 'Y', 'R', 'Q', 'P') {
    if ($used -contains "${letter}:") { continue }
    & "$env:SystemRoot\System32\subst.exe" "${letter}:" (Join-Path $work 'drive') | Out-Null
    if ($LASTEXITCODE -eq 0) { $drive = "${letter}:"; break }
  }
  if (-not $drive) { throw 'No free drive letter for the test' }
  $default = "$drive\default"

  foreach ($name in $scripts) {
    $text = [IO.File]::ReadAllText((Join-Path $devEnv $name))
    $text = $text.Replace('[Environment]::', '[SetupTestEnvironment]::').Replace('C:\dev', $default)
    [IO.File]::WriteAllText((Join-Path $copies $name), $text)
  }
  Copy-Item (Join-Path $PSScriptRoot '..\rust-toolchain.toml') $checkout
  # The render libraries' build: what it was started with.
  Set-Content -Encoding ascii (Join-Path $copies 'msvc.cmd') @(
    '@echo off',
    '>>"%SETUP_TEST_STATE%\calls.log" echo binary cache [%VCPKG_DEFAULT_BINARY_CACHE%]',
    '>>"%SETUP_TEST_STATE%\calls.log" echo msvc %*',
    'exit /b 0')

  $setup = [IO.File]::ReadAllText((Join-Path $devEnv 'setup-windows.ps1'))
  $ccacheSetup = [IO.File]::ReadAllText((Join-Path $devEnv 'setup-ccache-windows.ps1'))
  $qt = 'Qt\' + [regex]::Match($setup, "QtVersion = '([^']+)'").Groups[1].Value + '\msvc2022_64'
  $env:SETUP_TEST_SHA256 = [regex]::Match($ccacheSetup, "Sha256 = '([^']+)'").Groups[1].Value
  $env:SETUP_TEST_CCACHE = [regex]::Match($ccacheSetup, "Version = '([^']+)'").Groups[1].Value
  # What the setup looks for in Qt's folder.
  $env:SETUP_TEST_QT_FILES = Join-Path $work 'qt-files.txt'
  Set-Content -Encoding ascii $env:SETUP_TEST_QT_FILES (
    [regex]::Matches($setup, "'((?:bin|lib|plugins|translations)\\[^']+)'") | ForEach-Object { $_.Groups[1].Value })
  # ccache, pip and aqt, by the name of the file.
  $env:SETUP_TEST_TOOL = Join-Path $work 'tool.exe'
  Add-Type -OutputAssembly $env:SETUP_TEST_TOOL -OutputType ConsoleApplication -TypeDefinition @'
using System;
using System.IO;
static class Tool {
  static int Main(string[] arguments) {
    string settings = Path.Combine(Environment.GetEnvironmentVariable("SETUP_TEST_STATE"), "ccache.conf");
    string name = Path.GetFileNameWithoutExtension(System.Reflection.Assembly.GetExecutingAssembly().Location);
    if (name == "ccache" && arguments[0] == "--version") {
      Console.WriteLine("ccache version " + Environment.GetEnvironmentVariable("SETUP_TEST_CCACHE"));
    } else if (name == "ccache" && arguments[0] == "--set-config") {
      File.AppendAllText(settings, arguments[1] + "\r\n");
    } else if (name == "aqt") {
      string folder = Path.Combine(arguments[Array.IndexOf(arguments, "-O") + 1], arguments[3], "msvc2022_64");
      foreach (string file in File.ReadAllLines(Environment.GetEnvironmentVariable("SETUP_TEST_QT_FILES"))) {
        Directory.CreateDirectory(Path.GetDirectoryName(Path.Combine(folder, file)));
        File.WriteAllText(Path.Combine(folder, file), "");
      }
    }
    return 0;
  }
}
'@

  # A machine of its own: its variables and ccache's settings.
  function New-Machine([string]$Name) {
    $env:SETUP_TEST_STATE = Join-Path $work $Name
    New-Item -ItemType Directory -Force $env:SETUP_TEST_STATE | Out-Null
    [IO.File]::WriteAllText((Join-Path $env:SETUP_TEST_STATE 'Machine-Path.txt'), "$env:SystemRoot\System32")
  }
  function Get-State([string]$File) {
    $path = Join-Path $env:SETUP_TEST_STATE $File
    if (Test-Path $path) { return [IO.File]::ReadAllText($path) }
    return ''
  }
  # Runs a copied script; returns the calls it made.
  function Invoke-Copy([string]$What, [string]$Script, [string[]]$Arguments, [hashtable]$Environment = @{}) {
    foreach ($name in $variables) { Remove-Item "Env:$name" -ErrorAction SilentlyContinue }
    $env:MITCAD_RENDER_CUDA = '0'
    foreach ($name in $Environment.Keys) { Set-Item "Env:$name" $Environment[$name] }
    [IO.File]::WriteAllText((Join-Path $env:SETUP_TEST_STATE 'calls.log'), '')
    [IO.File]::WriteAllLines((Join-Path $env:SETUP_TEST_STATE 'arguments.txt'), $Arguments)
    # The script's stderr must not stop this one.
    $ErrorActionPreference = 'Continue'
    $output = (& powershell -NoProfile -ExecutionPolicy Bypass -File $PSCommandPath -Child (Join-Path $copies $Script) 2>&1 |
      Out-String -Width 4096)
    $status = $LASTEXITCODE
    # The script's error on the line of the failed check: a run's summary
    # quotes that line alone.
    $reason = [regex]::Match($output, '(?m)^ERROR: .*').Value.Trim()
    Test-That "${What}: the script succeeds" ($status -eq 0) "exit status $status $reason`n$output"
    return Get-State 'calls.log'
  }
  function Get-PresetEnvironment([string]$Repo) {
    # Missing after a failed setup: its checks fail and the other cases run.
    $path = Join-Path $Repo 'CMakeUserPresets.json'
    if (-not (Test-Path $path)) { return $null }
    $preset = Get-Content -Raw $path | ConvertFrom-Json
    return $preset.configurePresets[0].environment
  }

  New-Machine 'ccache'
  $calls = Invoke-Copy 'ccache alone' 'setup-ccache-windows.ps1' @("Dir=$drive\alone\tools\ccache\", "CacheDir=$drive\alone\cache\")
  Test-That 'ccache alone: moved from another drive into a new folder' (Test-Path "$drive\alone\tools\ccache\ccache.exe") $calls
  Test-Equal 'ccache alone: nothing is left beside it' ((Get-ChildItem "$drive\alone\tools").Name -join ' ') 'ccache'
  Test-That 'ccache alone: the cache folder is made' (Test-Path "$drive\alone\cache")
  Test-Equal 'ccache alone: its settings' (Get-State 'ccache.conf') "max_size=20G`r`ncache_dir=$drive\alone\cache`r`n"
  Test-Equal 'ccache alone: the PATH' (Get-State 'Machine-Path.txt') "$env:SystemRoot\System32;$drive\alone\tools\ccache"
  $calls = Invoke-Copy 'ccache again' 'setup-ccache-windows.ps1' @("Dir=$drive\alone\tools\ccache", 'MaxSize=5G')
  Test-That 'ccache again: no download' (-not $calls.Contains('download')) $calls
  Test-That 'ccache again: the size only' ((Get-State 'ccache.conf').EndsWith("cache`r`nmax_size=5G`r`n")) (Get-State 'ccache.conf')
  Test-Equal 'ccache again: the PATH' (Get-State 'Machine-Path.txt') "$env:SystemRoot\System32;$drive\alone\tools\ccache"
  $calls = Invoke-Copy 'ccache elsewhere' 'setup-ccache-windows.ps1' @("Dir=$drive\elsewhere\ccache") @{ SETUP_TEST_HOLD = '2' }
  Test-That 'ccache elsewhere: moved once its program is free' (Test-Path "$drive\elsewhere\ccache\ccache.exe") $calls
  Test-Equal 'ccache elsewhere: first on the PATH' (Get-State 'Machine-Path.txt') `
    "$env:SystemRoot\System32;$drive\elsewhere\ccache;$drive\alone\tools\ccache"

  New-Machine 'root'
  $root = "$drive\dev"
  $repo = "$drive\work\mitcad"
  $calls = Invoke-Copy 'a root' 'setup-windows.ps1' @("Root=$root\", "Repo=$repo\")
  foreach ($file in 'ccache\ccache.exe', 'ccache-cache', 'vcpkg\.git', 'vcpkg-cache', "$qt\bin\lrelease.exe", 'tools\aqt\Scripts\aqt.exe') {
    Test-That "a root: $file" (Test-Path (Join-Path $root $file)) $calls
  }
  Test-That 'a root: nothing in the default root' (-not (Test-Path $default))
  Test-That 'a root: no checkout folder in it' (-not (Test-Path "$root\src"))
  Test-Equal "a root: ccache's settings" (Get-State 'ccache.conf') "max_size=20G`r`ncache_dir=$root\ccache-cache`r`n"
  Test-Equal "a root: the user's binary cache" (Get-State 'User-VCPKG_DEFAULT_BINARY_CACHE.txt') "$root\vcpkg-cache"
  Test-Equal "a root: the user's render libraries" (Get-State 'User-MITCAD_RENDER_DEPS.txt') "$root\mitcad-render-deps"
  Test-Equal "a root: the user's CEF" (Get-State 'User-MITCAD_CEF_ROOT.txt') "$root\cef\distribution"
  Test-That "a root: the ports' build has the binary cache" ($calls.Contains("binary cache [$root\vcpkg-cache]")) $calls
  Test-That "a root: the render libraries' options, without GPU devices" (
    $calls.Contains("-Prefix $root\mitcad-render-deps -VcpkgRoot $root\vcpkg`r`n")) $calls
  $preset = Get-PresetEnvironment $repo
  Test-Equal 'a root: VCPKG_ROOT of the preset' $preset.VCPKG_ROOT "$drive/dev/vcpkg"
  Test-Equal 'a root: QT_ROOT_DIR of the preset' $preset.QT_ROOT_DIR "$drive/dev/$($qt.Replace('\', '/'))"
  Test-Equal 'a root: MITCAD_RENDER_DEPS of the preset' $preset.MITCAD_RENDER_DEPS "$drive/dev/mitcad-render-deps"

  # Again, without the separators, over a preset of the user's own.
  $path = Get-State 'Machine-Path.txt'
  [IO.File]::WriteAllText("$repo\CMakeUserPresets.json", 'my own')
  $calls = Invoke-Copy 'the root again' 'setup-windows.ps1' @("Root=$root", "Repo=$repo")
  Test-Equal 'the root again: the preset is kept' ([IO.File]::ReadAllText("$repo\CMakeUserPresets.json")) 'my own'
  Test-That 'the root again: nothing is fetched anew' (-not ($calls.Contains('download') -or $calls.Contains('git clone'))) $calls
  Test-Equal 'the root again: the PATH' (Get-State 'Machine-Path.txt') $path
  Test-Equal "the root again: the user's binary cache" (Get-State 'User-VCPKG_DEFAULT_BINARY_CACHE.txt') "$root\vcpkg-cache"

  New-Machine 'root-alone'
  $calls = Invoke-Copy 'a root alone' 'setup-windows.ps1' @("Root=$drive\second")
  Test-Equal 'a root alone: the checkout is under it' (Get-PresetEnvironment "$drive\second\src\mitcad").VCPKG_ROOT "$drive/second/vcpkg"

  New-Machine 'overrides'
  $calls = Invoke-Copy 'no root, with overrides' 'setup-windows.ps1' @("Repo=$drive\work\overrides") @{
    VCPKG_ROOT = "$drive\own\vcpkg"; QT_ROOT_DIR = "$drive\own\qt"; MITCAD_RENDER_DEPS = "$drive\own\render"
    VCPKG_DEFAULT_BINARY_CACHE = "$drive\own\cache" }
  Test-That "no root, with overrides: the render libraries' options" (
    $calls.Contains("-Prefix $drive\own\render -VcpkgRoot $drive\own\vcpkg`r`n")) $calls
  Test-That 'no root, with overrides: the binary cache' ($calls.Contains("binary cache [$drive\own\cache]")) $calls
  $preset = Get-PresetEnvironment "$drive\work\overrides"
  Test-Equal 'no root, with overrides: the preset' "$($preset.VCPKG_ROOT) $($preset.QT_ROOT_DIR) $($preset.MITCAD_RENDER_DEPS)" `
    "$drive/own/vcpkg $drive/own/qt $drive/own/render"

  New-Machine 'default'
  # The default root is not there, as on a new machine.
  Invoke-WhenFree { Rename-Item $default 'default-of-the-overrides' }
  $calls = Invoke-Copy 'no options' 'setup-windows.ps1' @()
  Test-That 'no options: ccache in the default root' (Test-Path "$default\ccache\ccache.exe") $calls
  Test-Equal "no options: ccache's settings" (Get-State 'ccache.conf') "max_size=20G`r`n"
  Test-That "no options: vcpkg's own binary cache" ($calls.Contains('binary cache []')) $calls
  Test-Equal "no options: the user's variables" (
    (Get-ChildItem $env:SETUP_TEST_STATE -Filter 'User-*').Name -join ' ') 'User-MITCAD_CEF_ROOT.txt'
  $preset = Get-PresetEnvironment "$default\src\mitcad"
  Test-Equal 'no options: the preset' "$($preset.VCPKG_ROOT) $($preset.QT_ROOT_DIR) $($preset.MITCAD_RENDER_DEPS)" `
    "$drive/default/vcpkg $drive/default/$($qt.Replace('\', '/')) $drive/default/mitcad-render-deps"
} finally {
  if ($drive) { & "$env:SystemRoot\System32\subst.exe" $drive /D | Out-Null }
  Remove-Item -Recurse -Force $work -ErrorAction SilentlyContinue
}
if ($failures -gt 0) {
  Write-Host "FAIL: $failures checks of the Windows setup's folders"
  exit 1
}
Write-Host "PASS: the Windows setup's folders"
