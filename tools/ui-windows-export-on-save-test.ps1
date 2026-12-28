# SPDX-License-Identifier: MIT
# check-all sources: app/files/ExportOnSave.cpp app/files/ExportOnSave.hpp app/files/ExportOnSaveDialog.cpp app/files/ExportOnSaveDialog.hpp
# check-all sources: app/files/ExportOnSaveText.hpp app/files/ExportOnSaveWriter.cpp app/files/ExportOnSaveWriter.hpp
# check-all sources: app/files/MainWindowExportOnSave.cpp app/files/FileDialogs.cpp core/model/src/document/export_on_save.rs core/model-api/src/export_on_save.rs core/ffi/src/export_on_save.rs
# Export on Save (mitcad#7241), in the build VM: the same driver scripts as
# the Linux test (tools/ui-export-on-save-test.sh) on a design mitcad-cli
# makes from tools/ui-scripts/export-on-save.json: light, turned on, saved,
# changed, another folder and a write-protected one (denied to this user);
# dark, exports that take long, Exit with Skip. The pictures go to the
# output folder.
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-export-on-save'),
  [string]$QtBin = '')
. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')
Ui-Init $App $Out $QtBin @{}
# A folder of this run: an older run's designs and files stay out of it.
$work = Join-Path $script:UiOut ('files-' + [Guid]::NewGuid().ToString('N').Substring(0, 8))
$locked = Join-Path $work 'light/locked'
foreach ($folder in @('light/exports', 'light/locked', 'dark')) {
  New-Item -ItemType Directory -Force (Join-Path $work $folder) | Out-Null
}
& $Cli run (Join-Path $PSScriptRoot 'ui-scripts/export-on-save.json') --save (Join-Path $work 'light/bracket.mitcad')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'export on save fixture creation failed' }
$on = Join-Path $work 'on.json'
[IO.File]::WriteAllText($on, '[{"cmd": "set_export_on_save", "formats": {"stl": {"refinement": "medium"}}}]')
& $Cli run $on --open (Join-Path $work 'light/bracket.mitcad') --save (Join-Path $work 'dark/bracket.mitcad')
if ($LASTEXITCODE -ne 0) { Ui-Fail 'export on save fixture with STL ticked creation failed' }
# A folder's read-only attribute does not keep files out: its access list.
# An administrator's session over SSH, where the build VM runs the tests, holds
# the restore privilege enabled, and Windows then makes folders and files in a
# folder whose access list denies them. A user's own session has it disabled:
# this process gives it up, and MitCad, started by it, does not get it.
Add-Type -TypeDefinition @'
using System;
using System.ComponentModel;
using System.Runtime.InteropServices;
public static class UiPrivilege {
  // TOKEN_PRIVILEGES with one privilege.
  [StructLayout(LayoutKind.Sequential, Pack = 4)]
  struct TokenPrivileges { public uint Count; public long Luid; public uint Attributes; }
  [DllImport("kernel32.dll")]
  static extern IntPtr GetCurrentProcess();
  [DllImport("kernel32.dll")]
  static extern bool CloseHandle(IntPtr handle);
  [DllImport("advapi32.dll", SetLastError = true)]
  static extern bool OpenProcessToken(IntPtr process, uint access, out IntPtr token);
  [DllImport("advapi32.dll", SetLastError = true, CharSet = CharSet.Unicode)]
  static extern bool LookupPrivilegeValueW(string system, string name, out long luid);
  [DllImport("advapi32.dll", SetLastError = true)]
  static extern bool AdjustTokenPrivileges(IntPtr token, bool disableAll, ref TokenPrivileges state, uint length,
                                           IntPtr previous, IntPtr needed);
  // Out of this process's token for good; nothing to do where it has none.
  public static void Remove(string name) {
    IntPtr token;
    if (!OpenProcessToken(GetCurrentProcess(), 0x28, out token)) { throw new Win32Exception(); } // ADJUST_PRIVILEGES, QUERY
    try {
      TokenPrivileges state = new TokenPrivileges();
      state.Count = 1;
      state.Attributes = 4; // SE_PRIVILEGE_REMOVED
      if (!LookupPrivilegeValueW(null, name, out state.Luid)) { throw new Win32Exception(); }
      if (!AdjustTokenPrivileges(token, false, ref state, 0, IntPtr.Zero, IntPtr.Zero)) { throw new Win32Exception(); }
    } finally {
      CloseHandle(token);
    }
  }
}
'@
[UiPrivilege]::Remove('SeRestorePrivilege')
$user = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
& icacls $locked /deny "*${user}:(WD,AD)" | Out-Null
if ($LASTEXITCODE -ne 0) { Ui-Fail 'the folder was not write-protected' }
$made = $null
try { $made = New-Item -ItemType Directory (Join-Path $locked 'made') } catch { Write-Host 'ok   the folder takes no new folder' }
if ($made) { Ui-Fail 'the write-protected folder still takes a new folder in this session' }
$env:MITCAD_TEST_SHOTS = $script:UiOut
$env:MITCAD_TEST_STEP_MS = '70'

# One start of MitCad with a script, until it ends.
function Run-Script([string]$Scheme, [string]$Name) {
  $env:MITCAD_TEST_WORK = Join-Path $work $Scheme
  $env:MITCAD_TEST_COLOR_SCHEME = $Scheme
  $env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot "ui-scripts/$Name.mitcad-ui"
  Ui-StartApp $Name @('--ui=qt', '--no-mcp', '--no-native-dialogs', '--open', (Join-Path $env:MITCAD_TEST_WORK 'bracket.mitcad'))
  # The handle read while the app runs: without it ExitCode stays empty
  # after the exit (Start-Process -PassThru).
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(150000)) { Ui-Fail "${Name}: the driver timed out" }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "${Name}: MitCad failed (exit code $exitCode)"
  }
  if ("$(Ui-LogText)" -match '(?m)^TestDriver: FAIL') { Ui-Fail "${Name}: a failed driver step" }
}

try {
  Run-Script 'light' 'export-on-save'
  Ui-ExpectLog 'TestDriver: done' 'turned on, saved, changed, another folder and a write-protected one'
  if (@(Get-ChildItem -Force -LiteralPath $locked).Count -gt 0) { Ui-Fail 'something was written into the write-protected folder' }
} finally {
  & icacls $locked /remove:d "*$user" | Out-Null
}
$env:MITCAD_TEST_JOB_SLEEP_MS = 'export on save=60000'
Run-Script 'dark' 'export-on-save-closing'
Ui-ExpectLog 'Export on Save: skipped at closing' 'Exit waited for the files, and Skip closed MitCad'
Ui-ExpectLog 'Document windows closed: empty process registry' 'MitCad quit'
$left = @(Get-ChildItem -Force -Recurse -Name (Join-Path $work 'dark') | Where-Object { $_ -match '[.]stl$|[.]mitcad-export' })
if ($left.Count -gt 0) { Ui-Fail "a skipped export left something behind: $left" }
foreach ($name in @('MITCAD_TEST_JOB_SLEEP_MS', 'MITCAD_TEST_INPUT')) {
  Remove-Item "Env:$name" -ErrorAction SilentlyContinue
}
Ui-StopApp
Write-Host 'PASS: export on save'
