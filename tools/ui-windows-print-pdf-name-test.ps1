# SPDX-License-Identifier: MIT
# check-all sources: app/printing tools/ui-scripts/print-pdf-name.mitcad-ui
# check-all sources: tools/ui-scripts/print-pdf-name-one.json tools/ui-scripts/print-pdf-name-two.json
# The file name the printer Microsoft Print to PDF offers for a drawing's
# print job (mitcad#5532, the record mitcad#5484 asked for) in the build VM.
# Nothing in MitCad decides that name: the dialog is the printer driver's.
# MitCad names the job after the saved design's file (mitcad#5484); this
# test prints a drawing to the printer and records what the driver's save
# dialog offers, with the Windows version:
#   1. ABC-0003.mitcad with one drawing: the job ABC-0003.
#   2. ABC-0003.mitcad with two drawings, Drawing2 printed: the job
#      ABC-0003 - Drawing2.
# The steps in the app are tools/ui-scripts/print-pdf-name.mitcad-ui (the
# drawing opened from the Browser, File > Print to the printer named by
# MITCAD_TEST_PRINTER in place of the system's print dialog). While the app
# waits in the driver's dialog, this script finds the dialog (a new window
# of class #32770: the app's own, one titled Save Print Output As, or any
# with a file name field, whatever the language of the Windows and the
# process that shows it; in session 0 it answers without counting as shown,
# mitcad#6348, so a hidden one is taken when it has a file name field),
# reads its title and its file
# name field, writes the PDF's path into the field and presses Save (the
# button's own click when the dialog takes no WM_COMMAND); the PDF must
# then appear. The Windows session is printed too: over SSH it is session
# 0, and a print that cannot start there (Qt's StartDoc failed), or a
# dialog that does not appear, fails with the system's words and every
# dialog there is at the time, shown or not.
#
# Each case prints a line
#   RESULT <case>: <Windows version>; job '<job name>'; dialog '<title>' offers '<file name>'
# and the same lines go into offered-file-names.txt in the output folder.
# The job names are checked; the offered names are only recorded (what
# the driver offers is not MitCad's to change). Skipped (77) on a machine
# without the printer.
#
# Usage: powershell -ExecutionPolicy Bypass -File tools\ui-windows-print-pdf-name-test.ps1 -App build\dev\mitcad.exe -Cli build\dev\tools\cli\mitcad-cli.exe [-Out dir] [-QtBin dir]
param(
  [string]$App,
  [string]$Cli,
  [string]$Out = (Join-Path $env:TEMP 'mitcad-ui-windows-print-pdf-name'),
  [string]$QtBin = '')

$printerName = 'Microsoft Print to PDF'
$printer = Get-CimInstance -ClassName Win32_Printer -Filter "Name='$printerName'" -ErrorAction SilentlyContinue
if (-not $printer) {
  Write-Host "SKIP: there is no printer '$printerName' on this machine"
  exit 77
}

. (Join-Path $PSScriptRoot 'ui-windows-lib.ps1')

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;

// The printer driver's save dialog, read and answered by its window
// messages (UI Automation lists no windows in session 0).
public static class PrintFileDialog {
    public delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc proc, IntPtr lparam);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr parent, EnumProc proc, IntPtr lparam);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder text, int max);
    [DllImport("user32.dll")] static extern int GetDlgCtrlID(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr GetParent(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wparam, IntPtr lparam);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr hwnd);
    [DllImport("user32.dll")] static extern bool IsWindow(IntPtr hwnd);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr wparam, StringBuilder lparam,
                                            uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr wparam, string lparam,
                                            uint flags, uint timeout, out IntPtr result);
    [DllImport("user32.dll")]
    static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr wparam, IntPtr lparam,
                                            uint flags, uint timeout, out IntPtr result);

    const uint WM_SETTEXT = 0x000C, WM_GETTEXT = 0x000D, WM_GETTEXTLENGTH = 0x000E, WM_COMMAND = 0x0111,
               BM_CLICK = 0x00F5;
    const uint SMTO_ABORTIFHUNG = 0x0002;
    // The common dialogs' file name: the combo box cmb13 (its edit field
    // inside) or, in the older layout, the edit field edt1. The Explorer
    // style dialog hosts its file name combo box without an id (0) and
    // gives the edit field inside it the id 1001 (seen on Windows 11
    // 22H2); its address bar has a toolbar of the same id, and an edit
    // field of a ComboBoxEx32 while one types an address.
    const int CMB13 = 0x47C, EDT1 = 0x480, EXPLORER_FILE_NAME_EDIT = 1001;

    static string ClassOf(IntPtr hwnd) {
        var cls = new StringBuilder(256);
        GetClassName(hwnd, cls, 256);
        return cls.ToString();
    }

    // A window's text, asked as the window's own thread answers it.
    public static string Text(IntPtr hwnd) {
        IntPtr length;
        if (SendMessageTimeout(hwnd, WM_GETTEXTLENGTH, IntPtr.Zero, IntPtr.Zero, SMTO_ABORTIFHUNG, 2000, out length) == IntPtr.Zero) {
            return null;
        }
        var text = new StringBuilder(length.ToInt32() + 2);
        IntPtr copied;
        if (SendMessageTimeout(hwnd, WM_GETTEXT, (IntPtr)text.Capacity, text, SMTO_ABORTIFHUNG, 2000, out copied) == IntPtr.Zero) {
            return null;
        }
        return text.ToString();
    }

    // Every dialog window (#32770) there is now, shown or not: those there
    // before the print are no answer to it.
    public static IntPtr[] AllDialogs() {
        var found = new List<IntPtr>();
        EnumWindows((h, l) => {
            if (ClassOf(h) == "#32770") found.Add(h);
            return true;
        }, IntPtr.Zero);
        return found.ToArray();
    }

    // The dialogs (#32770) not in `before` that can be the printer's,
    // shown or not (in session 0 the driver's dialog is there and answers,
    // but IsWindowVisible says no, mitcad#6348): those of the process, those
    // of any process whose title matches the pattern, and, whatever their
    // title (a Windows in another language names the dialog in its own
    // words) and process (should the driver show its dialog from a process
    // of its own), those with a file name field. A hidden one without that
    // field is another dialog, or the printer's not set up yet: the caller
    // looks again. Those with the field first, the topmost first.
    public static IntPtr[] Dialogs(int pid, string titlePattern, IntPtr[] before) {
        var found = new List<IntPtr>();
        var withoutField = new List<IntPtr>();
        var regex = new Regex(titlePattern);
        var old = new HashSet<IntPtr>(before ?? new IntPtr[0]);
        EnumWindows((h, l) => {
            if (ClassOf(h) == "#32770" && !old.Contains(h)) {
                if (FileNameField(h) != IntPtr.Zero) {
                    found.Add(h);
                } else if (IsWindowVisible(h)) {
                    uint owner;
                    GetWindowThreadProcessId(h, out owner);
                    if (owner == (uint)pid || regex.IsMatch(Text(h) ?? "")) withoutField.Add(h);
                }
            }
            return true;
        }, IntPtr.Zero);
        found.AddRange(withoutField);
        return found.ToArray();
    }

    // Every dialog (#32770) of every process, shown or not, with its title
    // and process, for a failure's report.
    public static string DescribeDialogs() {
        var text = new StringBuilder();
        EnumWindows((h, l) => {
            if (ClassOf(h) == "#32770") {
                text.AppendLine("'" + (Text(h) ?? "(no answer)") + "' of " + ProcessOf(h) +
                                (IsWindowVisible(h) ? ", shown" : ", not shown") +
                                (FileNameField(h) != IntPtr.Zero ? ", with a file name field" : ""));
            }
            return true;
        }, IntPtr.Zero);
        return text.ToString();
    }

    public static bool Exists(IntPtr hwnd) { return IsWindow(hwnd); }
    public static bool Shown(IntPtr hwnd) { return IsWindowVisible(hwnd); }

    public static string ProcessOf(IntPtr hwnd) {
        uint owner;
        GetWindowThreadProcessId(hwnd, out owner);
        try { return System.Diagnostics.Process.GetProcessById((int)owner).ProcessName + " (" + owner + ")"; }
        catch (ArgumentException) { return owner.ToString(); }
    }

    // The dialog's file name field, IntPtr.Zero before it has one.
    public static IntPtr FileNameField(IntPtr dialog) {
        IntPtr field = IntPtr.Zero;
        EnumChildWindows(dialog, (h, l) => {
            if (IsFileNameField(h)) {
                field = h;
                return false;
            }
            return true;
        }, IntPtr.Zero);
        return field;
    }

    static bool IsFileNameField(IntPtr h) {
        if (ClassOf(h) != "Edit") return false;
        int id = GetDlgCtrlID(h);
        if (id == EDT1) return true;
        IntPtr combo = GetParent(h);
        if (combo == IntPtr.Zero || ClassOf(combo) != "ComboBox") return false;
        if (GetDlgCtrlID(combo) == CMB13) return true;
        return id == EXPLORER_FILE_NAME_EDIT && ClassOf(GetParent(combo)) != "ComboBoxEx32";
    }

    // The dialog's controls (class, id, text), for a failure's report.
    public static string Describe(IntPtr dialog) {
        var text = new StringBuilder();
        EnumChildWindows(dialog, (h, l) => {
            string own = Text(h) ?? "(no answer)";
            if (own.Length > 80) own = own.Substring(0, 80) + "...";
            IntPtr parent = GetParent(h);
            text.AppendLine(ClassOf(h) + " id " + GetDlgCtrlID(h) + " parent " + ClassOf(parent) + " id " + GetDlgCtrlID(parent) + " '" + own + "'");
            return true;
        }, IntPtr.Zero);
        return text.ToString();
    }

    public static bool SetText(IntPtr hwnd, string text) {
        IntPtr result;
        return SendMessageTimeout(hwnd, WM_SETTEXT, IntPtr.Zero, text, SMTO_ABORTIFHUNG, 2000, out result) != IntPtr.Zero;
    }

    static IntPtr Button(IntPtr dialog, int id) {
        IntPtr button = IntPtr.Zero;
        EnumChildWindows(dialog, (h, l) => {
            if (ClassOf(h) == "Button" && GetDlgCtrlID(h) == id) { button = h; return false; }
            return true;
        }, IntPtr.Zero);
        return button;
    }

    // A button of the dialog pressed (IDOK 1 Save, IDCANCEL 2 Cancel), as
    // its click tells the dialog.
    public static void Press(IntPtr dialog, int id) {
        PostMessage(dialog, WM_COMMAND, (IntPtr)id, Button(dialog, id));
    }

    // The button clicked itself (its own mouse press and release, which
    // need no pointer on the screen), for a dialog that took no WM_COMMAND;
    // false when the dialog has no such button.
    public static bool Click(IntPtr dialog, int id) {
        IntPtr button = Button(dialog, id);
        if (button == IntPtr.Zero) return false;
        return PostMessage(button, BM_CLICK, IntPtr.Zero, IntPtr.Zero);
    }
}
'@

Ui-Init $App $Out $QtBin @{}

# The Windows version the names were offered on.
$current = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
$product = "$($current.ProductName)"
# ProductName says Windows 10 on Windows 11 too; its builds start at 22000.
if ([int]$current.CurrentBuild -ge 22000) { $product = $product -replace 'Windows 10', 'Windows 11' }
$windows = "$product $($current.DisplayVersion) (build $($current.CurrentBuild).$($current.UBR))" -replace '\s+', ' '
Write-Host "Windows: $windows"
Write-Host "Printer: $printerName on port $($printer.PortName)"
# The Windows session the app runs in (0 over SSH): a printer that asks for
# a file shows its dialog in the printing program's session.
$session = [Diagnostics.Process]::GetCurrentProcess().SessionId
Write-Host "Session: $session$(if ([Environment]::UserInteractive) { '' } else { ' (not interactive)' })"

$results = Join-Path $script:UiOut 'offered-file-names.txt'
Set-Content -Encoding utf8 $results @("# mitcad#5532: the file name $printerName offers for a drawing's print job",
                                         "Windows: $windows", "Printer port: $($printer.PortName)")

Remove-Item Env:MITCAD_TEST_PRINT_PDF -ErrorAction SilentlyContinue
$env:MITCAD_TEST_PRINTER = $printerName
$env:MITCAD_TEST_STEP_MS = '100'
$env:MITCAD_TEST_INPUT = Join-Path $PSScriptRoot 'ui-scripts/print-pdf-name.mitcad-ui'

# Print-Case name design-script drawing job: the design saved as
# ABC-0003.mitcad in a folder of the case's own, its drawing printed to the
# printer; the driver's dialog read and answered.
function Print-Case([string]$Name, [string]$Script, [string]$Drawing, [string]$Job) {
  Write-Host "--- $Name"
  $work = Join-Path $script:UiOut $Name
  New-Item -ItemType Directory -Force $work | Out-Null
  $design = Join-Path $work 'ABC-0003.mitcad'
  Remove-Item -Force $design -ErrorAction SilentlyContinue
  $made = Ui-Run $Cli run (Join-Path $PSScriptRoot "ui-scripts/$Script") --save $design
  if ($LASTEXITCODE -ne 0) { $made | ForEach-Object { Write-Host "     $_" }; Ui-Fail "the design of '$Name' was not made" }
  $pdf = Join-Path $work "$Name-printed.pdf"
  Remove-Item -Force $pdf -ErrorAction SilentlyContinue
  $env:MITCAD_TEST_WORK = $work
  $env:PN_DRAWING = $Drawing
  # The dialogs there before the app starts are not the printer's.
  $before = [PrintFileDialog]::AllDialogs()
  Ui-StartApp "print-pdf-name-$Name" @('--ui=qt', '--no-mcp', '--open', $design)

  # The driver's dialog, while the app prints.
  $dialog = [IntPtr]::Zero
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while ($clock.ElapsedMilliseconds -lt 120000) {
    $found = [PrintFileDialog]::Dialogs($script:UiProcess.Id, '^Save Print Output As$', $before)
    if ($found.Count -gt 0) { $dialog = $found[0]; break }
    if (Ui-Crashed) { Ui-Fail "the app ended before the printer asked for a file (exit code $($script:UiProcess.ExitCode))" }
    $log = "$(Ui-LogText)"
    if ($log.Contains('TestDriver: FAIL')) { Ui-Fail 'the test driver failed before the printer asked for a file' }
    # Qt's print engine could not start the job (StartDoc), as when the
    # printer may not show its dialog in this session: the system's reason
    # is in the line.
    if ($log -match '(?m)^.*StartDoc failed.*$') {
      Ui-Fail "the printer did not start the job in session ${session}: $($Matches[0].Trim())"
    }
    if ($log -match '(?m)^Print of .+ failed: .*$') { Ui-Fail "the print failed before the printer asked for a file: $($Matches[0])" }
    if ($log.Contains("Print dialog skipped (test): no printer $printerName")) { Ui-Fail "the app does not see the printer '$printerName'" }
    # The question whether to scale the sheet (mitcad#4582): the A4 sheet
    # does not go on the printer's paper as it is.
    if ((Ui-Windows '^Print$').Count -gt 0) { Ui-Fail 'the print asks to scale the A4 sheet to the paper' }
    # Printed without asking: the printer wrote its file by itself (a
    # port with a file name of its own, or a policy that saves without
    # asking), which is a result too.
    if ($log -match "(?m)^Printed drawing ${Drawing}: ") {
      $named = Ui-LastMatch '^Print dialog skipped \(test\): printing to printer .+ as job (.*)$'
      $line = "RESULT ${Name}: $windows; job '$named'; no dialog: printed without asking for a file (port $($printer.PortName))"
      Write-Host $line
      Add-Content -Encoding utf8 $results $line
      Ui-Fail "the printer asked for no file name in session $session"
    }
    Start-Sleep -Milliseconds 200
  }
  if ($dialog -eq [IntPtr]::Zero) {
    Write-Host '     the dialogs of every process:'
    [PrintFileDialog]::DescribeDialogs() -split "`r?`n" | Where-Object { $_ } | ForEach-Object { Write-Host "       $_" }
    Ui-Fail "no save dialog of the printer appeared in 120 s (session $session)"
  }
  $title = [PrintFileDialog]::Text($dialog)
  Write-Host "ok   the printer's dialog '$title' (process $([PrintFileDialog]::ProcessOf($dialog)), $(if ([PrintFileDialog]::Shown($dialog)) { 'shown' } else { 'not shown' }))"

  # Its file name field, filled in as the dialog sets up.
  $field = [IntPtr]::Zero
  $clock.Restart()
  while ($clock.ElapsedMilliseconds -lt 15000) {
    $field = [PrintFileDialog]::FileNameField($dialog)
    if ($field -ne [IntPtr]::Zero) { break }
    Start-Sleep -Milliseconds 200
  }
  if ($field -eq [IntPtr]::Zero) {
    Write-Host '     the dialog has no file name field; its controls:'
    [PrintFileDialog]::Describe($dialog) -split "`r?`n" | Where-Object { $_ } | ForEach-Object { Write-Host "       $_" }
    [PrintFileDialog]::Press($dialog, 2)
    Ui-Fail "the printer's dialog '$title' has no file name field"
  }
  # The name as it stays: read until it has not changed for a second.
  $offered = [PrintFileDialog]::Text($field)
  $stable = [Diagnostics.Stopwatch]::StartNew()
  $clock.Restart()
  while ($stable.ElapsedMilliseconds -lt 1000 -and $clock.ElapsedMilliseconds -lt 10000) {
    Start-Sleep -Milliseconds 200
    $now = [PrintFileDialog]::Text($field)
    if ($now -ne $offered) { $offered = $now; $stable.Restart() }
  }
  if ($null -eq $offered) { Ui-Fail "the file name field of the printer's dialog '$title' gave no text" }
  $named = Ui-LastMatch '^Print dialog skipped \(test\): printing to printer .+ as job (.*)$'
  $line = "RESULT ${Name}: $windows; job '$named'; dialog '$title' offers '$offered'"
  Write-Host $line
  Add-Content -Encoding utf8 $results $line

  # The PDF written where the field says.
  if (-not [PrintFileDialog]::SetText($field, $pdf)) {
    [PrintFileDialog]::Press($dialog, 2)
    Ui-Fail "the PDF's path could not be written into the printer's dialog"
  }
  [PrintFileDialog]::Press($dialog, 1)
  # A dialog that takes no WM_COMMAND for its Save gets the button's own
  # click; which of them closed it is written out.
  $clock.Restart()
  while ([PrintFileDialog]::Exists($dialog) -and $clock.ElapsedMilliseconds -lt 10000) { Start-Sleep -Milliseconds 200 }
  if ([PrintFileDialog]::Exists($dialog)) {
    Write-Host "note the dialog took no WM_COMMAND for Save in 10 s: its Save button clicked"
    if (-not [PrintFileDialog]::Click($dialog, 1)) {
      Write-Host '     the dialog has no Save button of id 1; its controls:'
      [PrintFileDialog]::Describe($dialog) -split "`r?`n" | Where-Object { $_ } | ForEach-Object { Write-Host "       $_" }
    }
    $clock.Restart()
    while ([PrintFileDialog]::Exists($dialog) -and $clock.ElapsedMilliseconds -lt 10000) { Start-Sleep -Milliseconds 200 }
  }
  if ([PrintFileDialog]::Exists($dialog)) {
    # Still open: another question of the dialog's (its controls show it),
    # then cancelled, so that the app ends.
    Write-Host "     the dialogs after Save:"
    [PrintFileDialog]::DescribeDialogs() -split "`r?`n" | Where-Object { $_ } | ForEach-Object { Write-Host "       $_" }
    Write-Host "     the printer's dialog's controls:"
    [PrintFileDialog]::Describe($dialog) -split "`r?`n" | Where-Object { $_ } | ForEach-Object { Write-Host "       $_" }
    [PrintFileDialog]::Press($dialog, 2)
    Ui-Fail "the printer's dialog took no Save"
  }
  Write-Host "ok   the PDF's path given, Save pressed"
  $null = $script:UiProcess.Handle
  if (-not $script:UiProcess.WaitForExit(180000)) {
    Ui-Fail 'the print driver timed out'
  }
  $exitCode = $script:UiProcess.ExitCode
  if ($null -ne $exitCode -and "$exitCode" -ne '' -and $exitCode -ne 0) {
    Ui-Fail "the print driver failed (exit code $exitCode)"
  }
  Ui-ExpectLog "Printed drawing ${Drawing}: 1 page(s), sheets " "$Drawing printed to $printerName"
  if ($named -ne $Job) { Ui-Fail "the print job is named '$named', not '$Job' (mitcad#5484)" }
  Write-Host "ok   the job is named '$Job'"
  # The spooler writes the file after the app has ended its job.
  $clock.Restart()
  while (-not ((Test-Path $pdf) -and (Get-Item $pdf).Length -gt 0) -and $clock.ElapsedMilliseconds -lt 60000) {
    Start-Sleep -Milliseconds 250
  }
  if (-not (Test-Path $pdf)) { Ui-Fail "the printer wrote no PDF at $pdf" }
  if ((Get-Item $pdf).Length -eq 0) { Ui-Fail "the printer wrote an empty PDF at $pdf" }
  Write-Host "ok   the printer wrote $pdf"
  Ui-StopApp
}

Print-Case 'one-drawing' 'print-pdf-name-one.json' 'Drawing1' 'ABC-0003'
Print-Case 'two-drawings' 'print-pdf-name-two.json' 'Drawing2' 'ABC-0003 - Drawing2'

Write-Host "The offered names, also in ${results}:"
Get-Content $results | Where-Object { $_.StartsWith('RESULT ') } | ForEach-Object { Write-Host "  $_" }
Ui-Finish 'Windows UI print file name offered by the PDF printer'
