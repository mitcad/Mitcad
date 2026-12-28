# SPDX-License-Identifier: MIT
# Shared helpers for the input-driven Windows UI tests in the build VM.
# Dot-source this file; it is not a script. The helpers mirror
# tools/ui-test-lib.sh (the Linux tests' xdotool helpers) and read the same
# log lines the app writes for tests ("View area ...", "Panel ... at x,y").
#
# The tests run over SSH, in session 0, whose window station has no input
# desktop: SendInput is refused (access denied), GetCursorPos fails, and UI
# Automation lists no windows there (they all report invisible). So the
# helpers post the mouse and keyboard messages a real device would cause
# (WM_MOUSEMOVE, WM_LBUTTONDOWN, WM_KEYDOWN, WM_CHAR) to the app's window.
# They go through Qt's Windows platform plugin like real input: Qt
# translates them into mouse and key events, and modifiers come from the
# keyboard state the helpers set while attached to the app's input queue
# (AttachThreadInput, SetKeyboardState), held until the app logs that it
# took the key (MITCAD_LOG_KEYS).
#
# Limits in session 0: popups opened by the posted keys (the menu bar's
# Alt+F, a drop-down's list) close as soon as they open. Popups the driver
# opens in the app stay open and take its input (context menus by `popup`,
# drop-down lists by `qt-choice`, the command search by `command
# tools.search`), as long as the app does not ask the system to activate
# them: the system refuses that in session 0, Qt sees the application lose
# the focus and closes every popup (the command search did, mitcad#1477; it
# now asks only while the system's foreground window is the app's, which it
# is not in session 0, mitcad#5556). The
# tests therefore start commands with shortcuts, which they assign in
# settings of their own (Ui-Init -Shortcuts, as Tools > Keyboard Shortcuts
# would), and type into dialogs, which are windows of their own. Qt never
# exposes the window there either, so the app draws the 3D view's frames
# directly (OcctViewer::requestFrame), and the view's picks work. Not
# covered: the system's input queue and the real cursor. The Linux tests
# (tools/ui-*.sh, real X input on Xvfb) cover the popups.

$ErrorActionPreference = 'Stop'

# The UI tests' .ps1 files stay pure ASCII: Windows PowerShell 5.1 reads a
# file without a byte order mark as ANSI, so a UTF-8 "x" sign in a script
# arrived mangled and never matched the app's log line (mitcad#1071).
# Expected texts with the multiplication sign use $Times in a double-quoted
# string ("wall 3600 ${Times} 2400 mm").
$Times = [string][char]0x00D7

# Ui-Run program arguments...: runs a program (the tests run mitcad-cli so)
# and gives its output with its standard error merged in, as plain text
# lines; $LASTEXITCODE is the program's. With $ErrorActionPreference Stop,
# Windows PowerShell 5.1 turns every standard error line of a redirected
# program (2>&1, *>, 2>$null) into a NativeCommandError that ends the
# script: a warning the command line tool printed on a successful save
# ("the design is saved without a preview", mitcad#5009) stopped the tests
# that save a design without bodies before the app started, and left
# those whose app was running to their timeout (0.91.0-rc3). Here the
# lines are kept as text; the exit code decides, as on Linux.
function Ui-Run {
  $program, $rest = $args
  $ErrorActionPreference = 'Continue'
  & $program @rest 2>&1 | ForEach-Object {
    if ($_ -is [System.Management.Automation.ErrorRecord]) { $_.ToString() } else { $_ }
  }
}

Add-Type -TypeDefinition @'
using System;
using System.Collections.Generic;
using System.Linq;
using System.Runtime.InteropServices;
using System.Text;
using System.Text.RegularExpressions;
using System.Threading;

public static class UiInput {
    public delegate bool EnumProc(IntPtr hwnd, IntPtr lparam);
    [DllImport("user32.dll")] static extern bool EnumWindows(EnumProc proc, IntPtr lparam);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr hwnd, out uint pid);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr hwnd, StringBuilder text, int max);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassName(IntPtr hwnd, StringBuilder text, int max);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr hwnd, uint msg, IntPtr wparam, IntPtr lparam);
    [DllImport("user32.dll")] static extern uint MapVirtualKey(uint code, uint type);
    [DllImport("user32.dll")] static extern short VkKeyScan(char ch);
    [DllImport("user32.dll", SetLastError = true)] static extern bool AttachThreadInput(uint attach, uint to, bool on);
    [DllImport("user32.dll")] static extern bool GetKeyboardState(byte[] state);
    [DllImport("user32.dll")] static extern bool SetKeyboardState(byte[] state);
    [DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeout(IntPtr hwnd, uint msg, IntPtr wparam, IntPtr lparam,
                                                               uint flags, uint timeout, out IntPtr result);

    const uint WM_KEYDOWN = 0x100, WM_KEYUP = 0x101, WM_SYSKEYDOWN = 0x104, WM_SYSKEYUP = 0x105;
    const uint WM_MOUSEMOVE = 0x200;
    const int VK_SHIFT = 0x10, VK_CONTROL = 0x11, VK_MENU = 0x12;
    const int VK_LSHIFT = 0xA0, VK_LCONTROL = 0xA2, VK_LMENU = 0xA4;

    // Top-level windows of a process whose title matches the pattern, in
    // Z order (the newest dialog first). Windows of session 0 report
    // invisible, so visibility is not asked.
    public static IntPtr[] Windows(int pid, string titlePattern) {
        var found = new List<IntPtr>();
        var regex = new Regex(titlePattern);
        EnumWindows((h, l) => {
            uint owner;
            GetWindowThreadProcessId(h, out owner);
            if (owner == (uint)pid) {
                var title = new StringBuilder(512);
                GetWindowText(h, title, 512);
                var cls = new StringBuilder(256);
                GetClassName(h, cls, 256);
                if (cls.ToString().StartsWith("Qt") && regex.IsMatch(title.ToString())) found.Add(h);
            }
            return true;
        }, IntPtr.Zero);
        return found.ToArray();
    }

    public static string Title(IntPtr hwnd) {
        var title = new StringBuilder(512);
        GetWindowText(hwnd, title, 512);
        return title.ToString();
    }

    [DllImport("user32.dll", EntryPoint = "IsWindow")] static extern bool IsWindowHandle(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr hwnd, uint command);
    const uint GW_OWNER = 4;

    // Whether the window still exists (a dialog's is destroyed once it
    // has closed and Qt deleted it).
    public static bool Exists(IntPtr hwnd) { return hwnd != IntPtr.Zero && IsWindowHandle(hwnd); }

    // The window that owns a top-level window: Qt makes a dialog's
    // transient parent (the window it was opened over) its owner.
    public static IntPtr Owner(IntPtr hwnd) { return GetWindow(hwnd, GW_OWNER); }

    static uint ThreadOf(IntPtr hwnd) {
        uint pid;
        return GetWindowThreadProcessId(hwnd, out pid);
    }

    // What the last key's modifiers needed besides setting them once (an
    // attach that failed, the state set again), for the test's output.
    public static string Note = "";

    static uint attachedFrom, attachedTo;

    // This thread shares the input queue, and so the keyboard state, of the
    // app's GUI thread while a key's modifiers are held: only then, as a
    // thread that reads no messages of its own, attached for long, can stall
    // the app's input (a whole key lost, mitcad#271). An attach that fails
    // is tried once more and noted.
    static void Attach(IntPtr hwnd) {
        uint self = GetCurrentThreadId(), target = ThreadOf(hwnd);
        if (attachedFrom == self && attachedTo == target) return;
        Detach();
        for (int attempt = 0; attempt < 2; attempt++) {
            if (AttachThreadInput(self, target, true)) {
                attachedFrom = self;
                attachedTo = target;
                return;
            }
            Note += "attaching thread " + self + " to the app's thread " + target + " failed (error " +
                    Marshal.GetLastWin32Error() + "); ";
            Sync(hwnd);
        }
    }

    public static void Detach() {
        if (attachedTo != 0) AttachThreadInput(attachedFrom, attachedTo, false);
        attachedFrom = attachedTo = 0;
    }

    [DllImport("user32.dll")] static extern IntPtr GetActiveWindow();
    [DllImport("user32.dll")] static extern IntPtr SetActiveWindow(IntPtr hwnd);
    [DllImport("user32.dll")] static extern IntPtr SetFocus(IntPtr hwnd);

    // The window made the active and focused one of the app's input queue
    // (Ui-Activate), through this thread attached to the queue for the
    // calls, which work only there. Whether it is active then.
    public static bool Activate(IntPtr hwnd) {
        Detach();
        uint self = GetCurrentThreadId(), target = ThreadOf(hwnd);
        if (!AttachThreadInput(self, target, true)) {
            Note = "attaching thread " + self + " to the app's thread " + target + " failed (error " +
                   Marshal.GetLastWin32Error() + "); ";
            return false;
        }
        try {
            SetActiveWindow(hwnd);
            SetFocus(hwnd);
            return GetActiveWindow() == hwnd;
        } finally {
            AttachThreadInput(self, target, false);
        }
    }

    static byte[] Modified(bool ctrl, bool shift, bool alt) {
        var state = new byte[256];
        GetKeyboardState(state);
        state[VK_CONTROL] = state[VK_LCONTROL] = (byte)(ctrl ? 0x80 : 0);
        state[VK_SHIFT] = state[VK_LSHIFT] = (byte)(shift ? 0x80 : 0);
        state[VK_MENU] = state[VK_LMENU] = (byte)(alt ? 0x80 : 0);
        return state;
    }

    // The modifiers held in the shared keyboard state now, as the app's key
    // log names them ("ctrl+shift").
    public static string Held() {
        var state = new byte[256];
        GetKeyboardState(state);
        var held = new List<string>();
        if ((state[VK_CONTROL] & 0x80) != 0) held.Add("ctrl");
        if ((state[VK_MENU] & 0x80) != 0) held.Add("alt");
        if ((state[VK_SHIFT] & 0x80) != 0) held.Add("shift");
        return string.Join("+", held);
    }

    // The modifiers Qt reads with GetKeyState while it handles the next
    // messages: the keyboard state of the input queue this thread shares
    // with the app's GUI thread. Set, then the app's thread waited for
    // (whatever it applies when it reads its messages is applied), and set
    // again if it did not hold.
    static void SetModifiers(IntPtr hwnd, bool ctrl, bool shift, bool alt) {
        Attach(hwnd);
        string wanted = string.Join("+", new[] { ctrl ? "ctrl" : null, alt ? "alt" : null, shift ? "shift" : null }
                                         .Where(name => name != null));
        for (int attempt = 0; attempt < 5; attempt++) {
            SetKeyboardState(Modified(ctrl, shift, alt));
            if (wanted.Length == 0) return;
            Sync(hwnd);
            string held = Held();
            if (held == wanted) return;
            Note += "the keyboard state lost " + wanted + " (held '" + held + "') before the key; set again; ";
        }
    }

    static void ReleaseModifiers(IntPtr hwnd) {
        SetModifiers(hwnd, false, false, false);
        Detach();
    }

    static bool Extended(int vk) {
        // Arrows, Insert, Delete, Home, End, Page Up and Down.
        return (vk >= 0x21 && vk <= 0x28) || vk == 0x2D || vk == 0x2E;
    }

    static void PostKey(IntPtr hwnd, int vk, bool alt) {
        uint scan = MapVirtualKey((uint)vk, 0);
        uint lparam = 1 | (scan << 16) | (Extended(vk) ? 1u << 24 : 0) | (alt ? 1u << 29 : 0);
        PostMessage(hwnd, alt ? WM_SYSKEYDOWN : WM_KEYDOWN, (IntPtr)vk, (IntPtr)(int)lparam);
        PostMessage(hwnd, alt ? WM_SYSKEYUP : WM_KEYUP, (IntPtr)vk,
                    (IntPtr)unchecked((int)(lparam | 0xC0000000u)));
    }

    // A key press and release with modifiers held. TranslateMessage in Qt's
    // event loop makes the character of the key down.
    public static void Key(IntPtr hwnd, int vk, bool ctrl, bool shift, bool alt) {
        bool modified = ctrl || shift || alt;
        Press(hwnd, vk, ctrl, shift, alt);
        if (modified) {
            // The state must hold until the app has taken the messages: a
            // busy app (a build beside the test) may take longer than the
            // pause, so its thread is waited for too. Not enough while the
            // app waits for a model job (see Ui-Key): an app that logs its
            // keys is waited for by the log.
            Thread.Sleep(120);
        }
        Release(hwnd, modified);
    }

    // The first half of Key: the modifiers set in the keyboard state the app
    // reads, and the key posted. Release, once the app has taken the key.
    public static void Press(IntPtr hwnd, int vk, bool ctrl, bool shift, bool alt) {
        Note = "";
        if (ctrl || shift || alt) SetModifiers(hwnd, ctrl, shift, alt);
        PostKey(hwnd, vk, alt);
    }

    public static void Release(IntPtr hwnd, bool modified) {
        // Also without modifiers, the app takes the key before the test
        // goes on: Qt takes the WM_CHAR that follows a key down as that
        // key's text, so characters typed after a key the app had not yet
        // handled (Tab, then 25, under load) would lose their first one
        // (mitcad#255).
        Sync(hwnd);
        if (modified) ReleaseModifiers(hwnd);
    }

    // Modifiers held for mouse input (Ui-ClickWith, a Ctrl+click): Qt reads
    // them with GetKeyState while it handles the buttons' messages, as for
    // a key. Unhold once the messages are posted: the app takes them first.
    public static void Hold(IntPtr hwnd, bool ctrl, bool shift, bool alt) {
        Note = "";
        SetModifiers(hwnd, ctrl, shift, alt);
    }

    public static void Unhold(IntPtr hwnd) {
        Sync(hwnd);
        ReleaseModifiers(hwnd);
    }

    const uint WM_NULL = 0, SMTO_NORMAL = 0;

    // Returns once the window's thread has handled the messages posted to it
    // before: a sent message is handled when the thread next looks for
    // messages, so the second one only after the posted ones the first call
    // found are done (up to 10 s each).
    static void Sync(IntPtr hwnd) {
        IntPtr result;
        SendMessageTimeout(hwnd, WM_NULL, IntPtr.Zero, IntPtr.Zero, SMTO_NORMAL, 10000, out result);
        Thread.Sleep(30);
        SendMessageTimeout(hwnd, WM_NULL, IntPtr.Zero, IntPtr.Zero, SMTO_NORMAL, 10000, out result);
    }

    const int VK_PAUSE = 0x13;

    // The sync key (Ui-Sync): Pause down and up, which the app takes before
    // its widgets do (framework/TestSync.hpp).
    public static void SyncKey(IntPtr hwnd) {
        PostKey(hwnd, VK_PAUSE, false);
    }

    const uint WM_CHAR = 0x102;

    // Text as characters (WM_CHAR, which Qt turns into key events with the
    // text), so that no modifiers are needed.
    public static void Type(IntPtr hwnd, string text, int delay) {
        foreach (char ch in text) {
            short scan = VkKeyScan(ch);
            uint code = scan == -1 ? 0 : MapVirtualKey((uint)(scan & 0xFF), 0);
            PostMessage(hwnd, WM_CHAR, (IntPtr)ch, (IntPtr)(int)(1 | (code << 16)));
            Thread.Sleep(delay);
        }
    }

    public static string Describe(int pid) {
        var text = new StringBuilder();
        EnumWindows((h, l) => {
            uint owner;
            GetWindowThreadProcessId(h, out owner);
            if (owner == (uint)pid) {
                var title = new StringBuilder(512);
                GetWindowText(h, title, 512);
                var cls = new StringBuilder(256);
                GetClassName(h, cls, 256);
                text.AppendLine(h.ToInt64() + " " + cls + " '" + title + "'");
            }
            return true;
        }, IntPtr.Zero);
        return text.ToString();
    }

    [StructLayout(LayoutKind.Sequential)] struct RECT { public int Left, Top, Right, Bottom; }
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr hwnd, out RECT rect);

    // Where the process' Qt windows are on the screen, as one rectangle:
    // left, top, width, height ($null for none), for a picture of them.
    public static int[] Place(int pid) {
        int left = int.MaxValue, top = int.MaxValue, right = int.MinValue, bottom = int.MinValue;
        foreach (IntPtr hwnd in Windows(pid, ".")) {
            RECT rect;
            if (!GetWindowRect(hwnd, out rect) || rect.Right - rect.Left < 8 || rect.Bottom - rect.Top < 8) continue;
            left = Math.Min(left, rect.Left);
            top = Math.Min(top, rect.Top);
            right = Math.Max(right, rect.Right);
            bottom = Math.Max(bottom, rect.Bottom);
        }
        return right > left && bottom > top ? new[] { left, top, right - left, bottom - top } : null;
    }

    static IntPtr Point(int x, int y) { return (IntPtr)((y << 16) | (x & 0xFFFF)); }

    public static void Move(IntPtr hwnd, int x, int y, int keys) {
        PostMessage(hwnd, WM_MOUSEMOVE, (IntPtr)keys, Point(x, y));
    }

    // A button's messages: down (WM_xBUTTONDOWN), up, double-click.
    public static void Button(IntPtr hwnd, uint message, int x, int y, int keys) {
        PostMessage(hwnd, message, (IntPtr)keys, Point(x, y));
    }

    [StructLayout(LayoutKind.Sequential)] struct POINT { public int X, Y; }
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr hwnd, ref POINT point);
    const uint WM_MOUSEWHEEL = 0x20A;

    // Wheel steps at a point of the window (client coordinates; the message
    // carries screen coordinates): a negative count turns towards the user.
    public static void Wheel(IntPtr hwnd, int x, int y, int steps) {
        var point = new POINT { X = x, Y = y };
        ClientToScreen(hwnd, ref point);
        PostMessage(hwnd, WM_MOUSEWHEEL, (IntPtr)((steps * 120) << 16), Point(point.X, point.Y));
    }
}
'@

$script:UiApp = $null
$script:UiOut = $null
$script:UiLog = $null
$script:UiProcess = $null
$script:UiWindow = [IntPtr]::Zero
$script:UiTarget = [IntPtr]::Zero
$script:UiMark = 0
$script:UiSettings = $null
$script:UiAutosave = $null
$script:UiResults = $null
$script:UiThumbnails = $null
# The pause after each step (Ui-Step) once the app answered the sync key:
# none by default (mitcad#839), as the Linux tests' ui_step: the sync key
# (Ui-Sync) waits for the input handled and no watched timer running, and
# each check waits for the line its step causes. Once the tests' first
# safety margin (700 ms, from before the sync key); a test can still ask
# for one with Ui-Init -StepPause.
$script:UiStepPause = 0
# Where and when the last button press was posted (Ui-Click): Qt makes a
# press within the double-click interval and a few pixels of the last one
# a double-click.
$script:UiLastPress = $null
# With MITCAD_UI_STEP_TIMES set, each step and app start prints where its
# time went ("time <step>: idle N ms, action N ms, sync N ms, pause N ms"):
# the app's share (idle, sync: its jobs, its answer to the sync key) apart
# from the test's own (mitcad#834).
$script:UiTimes = [bool]$env:MITCAD_UI_STEP_TIMES

# Ui-Init app out [qtBin] [shortcuts] [-StepPause ms]: where the app, its Qt
# and the test's files are; shortcuts (@{'sketch.create' = 'F7'}) go into
# the test's own settings, which the app reads from MITCAD_SETTINGS_DIR. A
# key of one context names its group ('shortcuts.sketch/tools.search' =
# 'F3', mitcad#720). StepPause: the pause after each step ($UiStepPause).
function Ui-Init([string]$App, [string]$Out, [string]$QtBin = '', [hashtable]$Shortcuts = @{},
                 [int]$StepPause = 0) {
  $script:UiStepPause = $StepPause
  $script:UiApp = (Resolve-Path $App).Path
  New-Item -ItemType Directory -Force $Out | Out-Null
  $script:UiOut = (Resolve-Path $Out).Path
  if (-not $QtBin) {
    $cache = Join-Path (Split-Path $script:UiApp) 'CMakeCache.txt'
    $qtDir = if (Test-Path $cache) { Select-String -Path $cache -Pattern '^Qt6_DIR:PATH=(.*)' } else { $null }
    if ($qtDir) { $QtBin = Join-Path $qtDir.Matches[0].Groups[1].Value '..\..\..\bin' }
  }
  if (-not $QtBin -or -not (Test-Path (Join-Path $QtBin 'Qt6Core.dll'))) {
    Write-Host "FAIL: Qt's bin directory not found; pass -QtBin"
    exit 1
  }
  $env:Path = (Resolve-Path $QtBin).Path + ';' + $env:Path
  if (-not (Test-Path (Join-Path (Split-Path $script:UiApp) 'opengl32.dll'))) {
    Write-Host "FAIL: no opengl32.dll next to $($script:UiApp); configure with -DMITCAD_MESA_DIR=C:/dev/mesa/bin"
    exit 1
  }
  # Settings of the test's own (shortcuts, recent files, preferences).
  $script:UiSettings = Join-Path $script:UiOut 'settings'
  Remove-Item -Recurse -Force $script:UiSettings -ErrorAction SilentlyContinue
  New-Item -ItemType Directory -Force (Join-Path $script:UiSettings 'Mitcad') | Out-Null
  $groups = [ordered]@{ 'shortcuts' = @() }
  foreach ($entry in $Shortcuts.GetEnumerator()) {
    $group = 'shortcuts'
    $key = [string]$entry.Key
    if ($key.Contains('/')) { $group, $key = $key -split '/', 2 }
    if (-not $groups.Contains($group)) { $groups[$group] = @() }
    $groups[$group] = @($groups[$group]) + "$key=$($entry.Value)"
  }
  $ini = @(foreach ($group in $groups.Keys) { "[$group]"; $groups[$group] })
  Set-Content -Encoding ascii (Join-Path $script:UiSettings 'Mitcad\Mitcad.ini') $ini
  # Autosave's recovery folder of the test's own: a killed app leaves its
  # files there, which neither the user's sessions nor other tests may see.
  $script:UiAutosave = Join-Path $script:UiOut 'autosave'
  Remove-Item -Recurse -Force $script:UiAutosave -ErrorAction SilentlyContinue
  # The store of computed results of the test's own (P7d), empty at the start.
  $script:UiResults = Join-Path $script:UiOut 'results'
  Remove-Item -Recurse -Force $script:UiResults -ErrorAction SilentlyContinue
  # Versions' previews of the test's own (P12e), not the user's local data.
  $script:UiThumbnails = Join-Path $script:UiOut 'thumbnails'
  Remove-Item -Recurse -Force $script:UiThumbnails -ErrorAction SilentlyContinue
  # No design lock (.<design file>.mitcad-lock) of an earlier run that was
  # stopped while its design was open (mitcad#6030): the output folder is
  # the same in every run, and a later run that cannot tell the lock's
  # writer is gone would find the design open elsewhere.
  Get-ChildItem -LiteralPath $script:UiOut -Recurse -Force -File -Filter '*.mitcad-lock' -ErrorAction SilentlyContinue |
    Remove-Item -Force -ErrorAction SilentlyContinue
  # The simulation studies' results cache of the test's own, empty at the
  # start (the Linux tests' XDG_CACHE_HOME): results an earlier run left in
  # the user's cache folder would be shown as "from the cache".
  $script:UiSimulationCache = Join-Path $script:UiOut 'simulation-cache'
  Remove-Item -Recurse -Force $script:UiSimulationCache -ErrorAction SilentlyContinue
  # Crash reports of this run only: an earlier run's report in the output
  # folder would be offered at start-up and block the window.
  Remove-Item -Recurse -Force (Join-Path $script:UiOut 'crashes') -ErrorAction SilentlyContinue
}

# Ui-IconsOnly: the toolbar's buttons without labels (Preferences >
# Display > Toolbar labels: Icons only), for a test in the Floating layout
# that clicks or counts toolbar buttons where they were laid out without
# labels: the Floating toolbar panel shows labels by default (mitcad#1990),
# which make its groups wider, and in session 0's 1028 px window more of
# them fold. Call it before Ui-StartApp. As ui_icons_only in
# tools/ui-test-lib.sh.
function Ui-IconsOnly {
  # The settings folder may not be there yet (the installer test's own).
  $ini = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
  New-Item -ItemType Directory -Force -Path (Split-Path $ini) | Out-Null
  Add-Content -Encoding ascii $ini @('[appearance]', 'ribbonLabels=icons')
}

# Ui-StartApp name arguments... [-Recovery] [-Updates] [-DefaultChrome]:
# starts Mitcad with its log in <out>\<name>.log and waits for the main
# window ("<document> - MitCad <version>", mitcad#1209). The app offers no
# recovery of autosaved work at start-up (--no-recovery: a test that killed it and starts it
# again would get the question) unless -Recovery is given, and checks for
# no updates unless -Updates is given (a test with a server of its own:
# MITCAD_UPDATE_URL). The window has the app's own default layout, Floating
# (mitcad#429, mitcad#7356, as on Linux), unless the arguments choose a
# layout (--chrome) or MITCAD_TEST_LOOK_CHROME names one, or -Docked asks
# for the Docked one with the toolbar's icons only (Ui-IconsOnly), for a
# test about that layout; -DefaultChrome, which left the layout to the
# default when the tests started Docked, is kept for the callers and
# changes nothing. File dialogs are Qt's own
# (--no-native-dialogs) unless -NativeDialogs is given (mitcad#6553: the
# system's).
function Ui-StartApp([string]$Name, [string[]]$Arguments = @(), [switch]$Recovery, [switch]$Updates,
                     [switch]$DefaultChrome, [int]$ViewSeconds = 6, [switch]$NativeDialogs, [switch]$Docked) {
  # Checks the log of the start before too (Ui-CheckViewEvents), which the
  # app may have ended by itself.
  Ui-StopApp
  $script:UiLog = Join-Path $script:UiOut "$Name.log"
  Remove-Item -Force $script:UiLog -ErrorAction SilentlyContinue
  $env:QT_FORCE_STDERR_LOGGING = '1'
  # Where faces, edges and vertices can be clicked ("Pick face ... at x,y").
  $env:MITCAD_LOG_PICKS = '1'
  # The bodies' volumes before and after each change ("Body ... -> b mm3").
  $env:MITCAD_LOG_VOLUMES = '1'
  # What typed-in text fields hold ("File dialog Save As: <path>"), so a
  # failed run shows what a typed path or value became (mitcad#102).
  $env:MITCAD_LOG_TYPED_TEXT = '1'
  # The keys the app takes, with the modifiers it saw ("Key press: F9 with
  # shift (native 120)"): Ui-Key holds the modifiers until then (mitcad#271).
  $env:MITCAD_LOG_KEYS = '1'
  $script:UiKeyLog = $null
  # The sync key's answers ("Sync <n>", Ui-Sync).
  $env:MITCAD_TEST_SYNC = '1'
  $script:UiSyncOn = $null
  # The wheel over a panel's closed drop-down steps its choice (Ui-WheelLogged),
  # as before mitcad#3593: a drop-down's list closes as soon as it opens in
  # session 0. The Linux tests keep the wheel from choosing and check it
  # (tools/ui-extrude-curved-profile-test.sh).
  # A test of the product's rule sets $script:UiWheelScrolls first
  # (tools/ui-windows-preferences-wheel-test.ps1).
  if ($script:UiWheelScrolls) { Remove-Item Env:MITCAD_TEST_WHEEL_CHOOSES -ErrorAction SilentlyContinue }
  else { $env:MITCAD_TEST_WHEEL_CHOOSES = '1' }
  # Settings in an INI file of the test's own, not the user's registry.
  $env:MITCAD_SETTINGS_DIR = $script:UiSettings
  # No update checks (mitcad#9): the tests make no network requests.
  if ($Updates) { Remove-Item Env:MITCAD_NO_UPDATE_CHECK -ErrorAction SilentlyContinue }
  else { $env:MITCAD_NO_UPDATE_CHECK = '1' }
  # The first dimension of a drawn sketch scales nothing (mitcad#860), as in
  # the Linux tests.
  $env:MITCAD_SKETCH_FIRST_DIMENSION_SCALE = '0'
  # A new sketch on a face starts empty (mitcad#2051), as in the Linux
  # tests; a test of the face's outline sets it to 1 first.
  if (-not $env:MITCAD_SKETCH_PROJECT_FACE) { $env:MITCAD_SKETCH_PROJECT_FACE = '0' }
  # No question whether to activate a picked face's component (mitcad#960),
  # as in the Linux tests; a test of the question sets it to 1 first.
  if (-not $env:MITCAD_ASK_ACTIVATE_COMPONENT) { $env:MITCAD_ASK_ACTIVATE_COMPONENT = '0' }
  # Command panels start from their defaults, not from the values given on
  # an earlier OK (mitcad#1028), as in the Linux tests; a test of the
  # remembered values sets it to 1 first.
  if (-not $env:MITCAD_REMEMBER_PANEL_VALUES) { $env:MITCAD_REMEMBER_PANEL_VALUES = '0' }
  # Each start opens its design as if for the first time, not with the rows
  # and groups an earlier start folded (mitcad#6572), as in the Linux tests; a
  # test of that memory sets it to 1 first.
  if (-not $env:MITCAD_REMEMBER_DESIGN_FOLDS) { $env:MITCAD_REMEMBER_DESIGN_FOLDS = '0' }
  # MitCad starts on an empty design, not on the Start tab (mitcad#1258), as
  # in the Linux tests; a test of the Start page sets it to 1 first.
  if (-not $env:MITCAD_START_PAGE) { $env:MITCAD_START_PAGE = '0' }
  # No owner file beside designs outside projects (mitcad#5170), as in the
  # Linux tests; a test of the lock sets it to 1 first.
  if (-not $env:MITCAD_DESIGN_LOCKS) { $env:MITCAD_DESIGN_LOCKS = '0' }
  # A new design opens in the isometric view with its origin hidden, not
  # looking at Top with the origin shown (mitcad#1683), as in the Linux
  # tests; a test of the new design's start sets it to 1 first.
  if (-not $env:MITCAD_NEW_DESIGN_VIEW) { $env:MITCAD_NEW_DESIGN_VIEW = '0' }
  # New designs Hybrid without the preset question (mitcad#3547), as in the
  # Linux tests; a test of the question sets it to 'ask' first.
  if (-not $env:MITCAD_DESIGN_PRESET) { $env:MITCAD_DESIGN_PRESET = 'hybrid' }
  # The interface in English whatever the VM's language (mitcad#1460), as in
  # the Linux tests: the tests read English texts. A test of the language
  # passes --language, which comes first.
  $env:MITCAD_LANGUAGE = 'en'
  # A test with a recovery folder of its own sets $script:UiAutosave (or
  # $script:UiThumbnails below) after Ui-Init: a variable this function sets
  # whatever it was is written over (mitcad#6347; checked by
  # tools/light-checks/ui-windows-env.py).
  $env:MITCAD_AUTOSAVE_DIR = $script:UiAutosave
  # Crash reports of the test's own (mitcad#62): none offered from the user's.
  $env:MITCAD_CRASH_DIR = Join-Path $script:UiOut 'crashes'
  # A picture of the screen at a failed test driver step (mitcad#5742) or
  # at a failure of the test's own (Ui-FailurePicture):
  # screen.fail-<script line>.png in the test's output folder.
  $env:MITCAD_TEST_FAILURE_PICTURE = Join-Path $script:UiOut 'screen'
  $env:MITCAD_THUMBNAIL_DIR = $script:UiThumbnails
  $env:MITCAD_SIMULATION_CACHE = $script:UiSimulationCache
  # The store of computed results (P7d) is off unless a test turns it on
  # (Ui-ResultStore), as in the Linux tests.
  if (-not $env:MITCAD_RESULT_STORE) { $env:MITCAD_RESULT_STORE = 'off' }
  # The app writes its log into the file as it goes (stderr is unbuffered),
  # so the helpers read it meanwhile.
  $options = @()
  if (-not $NativeDialogs) { $options += '--no-native-dialogs' }
  if (-not $Recovery) { $options += '--no-recovery' }
  # A look review's run (tools/ui-windows-drafting-look-test.ps1,
  # mitcad#5347): the layout and the theme it asks for, the toolbar as it
  # is by default (its labels), and the pictures of the `look` steps.
  if ($env:MITCAD_TEST_LOOK_THEME -and (Test-Path (Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'))) {
    $iniFile = Join-Path $script:UiSettings 'Mitcad\Mitcad.ini'
    if (-not (Select-String -Path $iniFile -Pattern '^\[appearance\]' -Quiet)) {
      Add-Content -Encoding ascii $iniFile @('[appearance]', "theme=$($env:MITCAD_TEST_LOOK_THEME)")
    }
    # A test whose ink checks read black ink on white (drafting-images'
    # image and PDF page, black by their files): the Model tab's drawing
    # area white whatever the theme (Preferences > Display's choice).
    if ($env:MITCAD_TEST_LOOK_MODEL_BACKGROUND -and
        -not (Select-String -Path $iniFile -Pattern '^\[drafting\]' -Quiet)) {
      Add-Content -Encoding ascii $iniFile @('[drafting]', "background\model=$($env:MITCAD_TEST_LOOK_MODEL_BACKGROUND)")
    }
  }
  if ($env:MITCAD_TEST_LOOK_CHROME -and -not ($Arguments | Where-Object { $_ -like '--chrome*' })) {
    $options += "--chrome=$($env:MITCAD_TEST_LOOK_CHROME)"
  } elseif ($Docked -and -not ($Arguments | Where-Object { $_ -like '--chrome*' })) {
    $options += '--chrome=docked'
    Ui-IconsOnly
  }
  $null = $DefaultChrome # kept for the callers; the default is the default now (above)
  $arguments = ($options + $Arguments | ForEach-Object { '"' + $_ + '"' }) -join ' '
  $script:UiProcess = Start-Process -FilePath $script:UiApp -ArgumentList $arguments -PassThru `
    -RedirectStandardError $script:UiLog -RedirectStandardOutput (Join-Path $script:UiOut "$Name.out")
  $script:UiMark = 0
  $script:UiLastPress = $null
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    $windows = [UiInput]::Windows($script:UiProcess.Id, ' - MitCad [^ ]+$')
    if ($windows.Count -gt 0) { break }
    Start-Sleep -Milliseconds 50
  } while ($clock.ElapsedMilliseconds -lt 20000)
  if ($windows.Count -eq 0) { Ui-Fail 'the Mitcad window did not appear' }
  $window = $clock.ElapsedMilliseconds
  $script:UiWindow = $windows[0]
  $script:UiTarget = $script:UiWindow
  # The view logs its area once it is laid out and drawn; a design that
  # computes long at the start (modelled threads) waits longer.
  Ui-ExpectLog 'View area' 'the 3D view is up' $ViewSeconds | Out-Null
  $view = $clock.ElapsedMilliseconds
  # Then the app has handled its start (what it set going, such as the
  # window's first layouts, logged) and computes nothing, as the Linux
  # tests' ui_start_app waits (mitcad#870: a fixed 1.5 s before); an app
  # without the sync (an earlier release in an update test) gets the pause.
  Ui-WaitIdle
  if (-not $script:UiSyncOn) { Start-Sleep -Milliseconds 1500 }
  if ($script:UiTimes) {
    Write-Host "time start ${Name}: window $window ms, the 3D view $view ms, idle $($clock.ElapsedMilliseconds) ms"
  }
}

function Ui-StopApp {
  [UiInput]::Detach()
  if ($script:UiProcess) {
    if (-not $script:UiProcess.HasExited) {
      $script:UiProcess.Kill()
      $script:UiProcess.WaitForExit(10000) | Out-Null
    }
    # A process that has exited has closed its files (its log, locks and
    # autosaves): no pause then (mitcad#870).
    if (-not $script:UiProcess.HasExited) { Start-Sleep -Milliseconds 300 }
    $script:UiProcess = $null
    Ui-CheckViewEvents
  }
}

# Ui-CheckViewEvents: fails when the app logged a view operation that OCCT
# refused ("OCCT view event failed: ..."): it goes on after one, so neither
# its exit code nor the test driver's steps show it. Called as each start
# of the app is stopped (Ui-StopApp, and so before Ui-StartApp's next log
# and by Ui-Finish), not once a test has failed (Ui-Fail stops the app too).
$script:UiFailing = $false
function Ui-CheckViewEvents {
  if ($script:UiFailing) { return }
  # The line itself: the driver's echo of a step that names the text
  # (expect-never '...|OCCT view event failed') begins with "TestDriver:".
  $failed = @((Ui-LogLines) | Where-Object { $_.StartsWith('OCCT view event failed:') })
  if ($failed.Count -gt 0) { Ui-Fail "OCCT reported a failed view operation: $($failed[0])" }
}

function Ui-LogLines {
  $text = Ui-LogText
  if ($null -eq $text) { return @() }
  return $text -split "`r?`n"
}

# Ui-LogText: the whole log as one string ($null before there is one). The
# helpers that poll the log search it with .NET calls: a PowerShell
# pipeline over every line (Where-Object, Select-Object -Skip) takes tens
# of milliseconds once a session's log has thousands of lines, on each
# poll (mitcad#834).
function Ui-LogText {
  if (-not $script:UiLog -or -not (Test-Path $script:UiLog)) { return $null }
  $stream = [System.IO.File]::Open($script:UiLog, 'Open', 'Read', 'ReadWrite')
  try { $reader = New-Object System.IO.StreamReader $stream; return $reader.ReadToEnd() } finally { $stream.Dispose() }
}

# Ui-CountLog "regex": how many times the (multi-line) pattern matches the log.
function Ui-CountLog([string]$Pattern) {
  $text = Ui-LogText
  if ($null -eq $text) { return 0 }
  return [regex]::Matches($text, $Pattern).Count
}

# Ui-NewLines: the log's lines since the mark (Ui-Mark), as
# "Ui-LogLines | Select-Object -Skip <mark>" gives them.
function Ui-NewLines {
  $lines = @(Ui-LogLines)
  $from = [Math]::Max(0, $script:UiMark)
  if ($from -ge $lines.Count) { return @() }
  return $lines[$from..($lines.Count - 1)]
}

# Ui-LastLineWith "text" [-Start]: the last line of the log that contains
# the text (with -Start: begins with it), $null for none.
function Ui-LastLineWith([string]$Text, [switch]$Start) {
  $log = Ui-LogText
  if (-not $log) { return $null }
  $at = $log.Length
  while ($at -gt 0) {
    $at = $log.LastIndexOf($Text, $at - 1, [StringComparison]::Ordinal)
    if ($at -lt 0) { return $null }
    $begin = $log.LastIndexOf("`n", [Math]::Max(0, $at - 1), [StringComparison]::Ordinal) + 1
    if ($at -eq 0) { $begin = 0 }
    if ($Start -and $begin -ne $at) { continue }
    $end = $log.IndexOf("`n", $at, [StringComparison]::Ordinal)
    if ($end -lt 0) { $end = $log.Length }
    return $log.Substring($begin, $end - $begin).TrimEnd("`r")
  }
  return $null
}

# Ui-FailurePicture: a picture of the screen at the test's failure
# (mitcad#5743, as ui_failure_picture in tools/ui-test-lib.sh), taken by
# Ui-Fail while the app is still up: MITCAD_TEST_FAILURE_PICTURE.fail-<line>.png
# (Ui-StartApp sets it), <line> the test script's line of the call that
# failed, a PNG of at most about 300 kB. The app's own test driver is asked
# first, when it runs a script: over SSH, in session 0, there is no screen to
# read, but the driver has its windows' pictures. Then the screen where the
# app's windows are. None when the app has ended or its driver took one at
# its own failed step. Prints "the screen at the failure: <path>", or in one
# line why there is none; it never stops the test's report.
function Ui-FailurePicture($Stack) {
  $prefix = $env:MITCAD_TEST_FAILURE_PICTURE
  if (-not $prefix -or -not $script:UiProcess -or $script:UiProcess.HasExited) { return }
  try {
    $log = "$(Ui-LogText)"
    if ($log -match '(?m)^TestDriver: FAIL line') { return }
    $line = Ui-ScriptLine $Stack
    $picture = "$prefix.fail-$line.png"
    Remove-Item -Force $picture -ErrorAction SilentlyContinue
    $why = ''
    if (-not (($log -match '(?m)^TestDriver: ') -and (Ui-DriverPicture "$prefix.request" $line $picture))) {
      $why = Ui-ScreenPicture $picture
    }
    if ($why) {
      Write-Host "note: no picture of the screen at the failure ($why)"
    } else {
      Write-Host "the screen at the failure: $picture"
    }
  } catch {
    Write-Host "note: no picture of the screen at the failure ($("$_" -replace '\s+', ' '))"
  }
}

# Ui-ScriptLine stack: the test script's line of the innermost call from it
# (a frame of a file that is not a shared library, ui-windows-*lib.ps1), 0
# for none.
function Ui-ScriptLine($Stack) {
  foreach ($frame in $Stack) {
    if ($frame.ScriptName -and (Split-Path -Leaf $frame.ScriptName) -notlike '*lib.ps1') {
      return $frame.ScriptLineNumber
    }
  }
  return 0
}

# Ui-DriverPicture request line picture: the app's test driver takes the
# picture (TestDriver::takeRequestedPicture) and logs that it did, within
# 10 s; whether there is one.
function Ui-DriverPicture([string]$Request, [int]$Line, [string]$Picture) {
  $answer = '(?m)^TestDriver: (no picture of )?the screen at the failure \('
  $before = Ui-CountLog $answer
  # Whole at once: the driver may look between its creation and its text.
  Set-Content -Encoding ascii "$Request.new" "$Line"
  Move-Item -Force "$Request.new" $Request
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while ($clock.ElapsedMilliseconds -lt 10000 -and -not $script:UiProcess.HasExited -and
         (Ui-CountLog $answer) -eq $before) {
    Start-Sleep -Milliseconds 100
  }
  Remove-Item -Force $Request -ErrorAction SilentlyContinue
  return (Test-Path $Picture) -and (Get-Item $Picture).Length -gt 0
}

# Ui-ScreenPicture picture: the screen where the app's windows are, made
# smaller in steps of three quarters until the PNG fits 300 kB; '' or why
# there is none.
function Ui-ScreenPicture([string]$Picture) {
  $place = [UiInput]::Place($script:UiProcess.Id)
  if (-not $place) { return 'the app has no window' }
  Add-Type -AssemblyName System.Drawing
  $shot = New-Object System.Drawing.Bitmap $place[2], $place[3]
  try {
    $graphics = [System.Drawing.Graphics]::FromImage($shot)
    try {
      $graphics.CopyFromScreen($place[0], $place[1], 0, 0, $shot.Size)
    } catch {
      return 'this session has no screen to read'
    } finally {
      $graphics.Dispose()
    }
    # A session without a desktop gives one color, not an error: no two of
    # the points of a grid over the picture differ.
    $first = $shot.GetPixel(0, 0)
    $differs = $false
    for ($y = 0; $y -lt $shot.Height -and -not $differs; $y += 7) {
      for ($x = 0; $x -lt $shot.Width; $x += 7) {
        if ($shot.GetPixel($x, $y) -ne $first) { $differs = $true; break }
      }
    }
    if (-not $differs) { return 'this session has no screen to read' }
    $width, $height = $shot.Width, $shot.Height
    $shot.Save($Picture, [System.Drawing.Imaging.ImageFormat]::Png)
    while ((Get-Item $Picture).Length -gt 300000 -and $width -gt 200) {
      $width, $height = [int]($width * 0.75), [Math]::Max(1, [int]($height * 0.75))
      $smaller = New-Object System.Drawing.Bitmap $shot, $width, $height
      try { $smaller.Save($Picture, [System.Drawing.Imaging.ImageFormat]::Png) } finally { $smaller.Dispose() }
    }
    return ''
  } finally {
    $shot.Dispose()
  }
}

function Ui-Fail([string]$Message) {
  $script:UiFailing = $true
  Write-Host "FAIL: $Message"
  Ui-FailurePicture (Get-PSCallStack)
  if ($script:UiProcess -and -not $script:UiProcess.HasExited) {
    Write-Host '     windows:'
    [UiInput]::Describe($script:UiProcess.Id) -split "`r?`n" | Where-Object { $_ } | ForEach-Object { Write-Host "       $_" }
  }
  $lines = @(Ui-LogLines)
  # The step the driver failed at, when the lines of the app's shutdown (two
  # windows of them, mitcad#7650) pushed it out of the last ones.
  for ($i = 0; $i -lt $lines.Count - 40; $i++) {
    if ($lines[$i] -match '^TestDriver: (FAIL line|the screen at the failure|no picture of the screen)') {
      Write-Host "     $($lines[$i])"
    }
  }
  $lines | Select-Object -Last 40 | ForEach-Object { Write-Host "     $_" }
  Ui-StopApp
  exit 1
}

function Ui-Crashed { return $script:UiProcess.HasExited }

# Ui-WaitIdle: waits (up to 60 s) until the app computes nothing: every job
# that logged "Computing <label> started" (one that took over 50 ms; P7)
# has logged its end. While a job's progress dialog shows, the window takes
# no input, so UI steps wait first, as tools/ui-test-lib.sh does. Idle is
# confirmed by a sync (Ui-Sync): a job in its first 50 ms, or one a watched
# timer is about to start (a preview after a change), has not logged its
# start yet; input posted then waited in Qt's queue and went to the window
# the job's progress dialog blocked, which dropped it (a click lost under
# load, mitcad#271).
function Ui-WaitIdle {
  # Polled at 50 ms (a job's end is mostly a moment away), up to 60 s.
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    if (Ui-Computing) { Start-Sleep -Milliseconds 50; continue }
    Ui-Sync
    if (-not (Ui-Computing)) { return }
  } while ($clock.ElapsedMilliseconds -lt 60000)
  Write-Host 'note: the app was still computing after 60 s'
}

function Ui-Computing {
  $text = Ui-LogText
  if ($null -eq $text) { return $false }
  # Per line, as 'Computing .* started$' and 'Computing .* (done in|...)'.
  $started = [regex]::Matches($text, '(?m)Computing [^\r\n]* started\r?$').Count
  $ended = [regex]::Matches($text, 'Computing [^\r\n]* (done in|cancelled after) [0-9]+ ms').Count
  return $started -gt $ended
}

# Ui-Sync: posts the sync key (Pause) to the app and waits (up to 20 s) for
# its answer "Sync <n>", which the app logs once the input before it is
# handled and no watched timer runs (framework/TestSync.hpp, as ui_sync in
# tools/ui-test-lib.sh). Nothing with an app that has no sync ("Test sync
# on" not logged, as an earlier release in an update test).
function Ui-Sync {
  if (-not $script:UiProcess -or $script:UiProcess.HasExited) { return }
  if ($null -eq $script:UiSyncOn) {
    $script:UiSyncOn = "$(Ui-LogText)".Contains('Test sync on')
  }
  if (-not $script:UiSyncOn) { return }
  # Lines '^Sync [0-9]+$'.
  $answer = '(?m)^Sync [0-9]+\r?$'
  $before = Ui-CountLog $answer
  [UiInput]::SyncKey($script:UiWindow)
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while ($clock.ElapsedMilliseconds -lt 20000) {
    if ((Ui-CountLog $answer) -gt $before) { return }
    if ($script:UiProcess.HasExited) { return }
    Start-Sleep -Milliseconds 20
  }
  Write-Host 'note: no answer to the sync key in 20 s'
}

# Ui-Step "description" { action }: runs a UI action (once the app computes
# nothing), waits until the app has handled it (Ui-Sync) and checks for
# crashes.
function Ui-Step([string]$Name, [scriptblock]$Action) {
  # The action runs in a scope below this one and sees its variables: the
  # timings' names are the step's own, no test's.
  $uiStepClock = [Diagnostics.Stopwatch]::StartNew()
  Ui-WaitIdle
  $uiStepIdle = $uiStepClock.ElapsedMilliseconds
  & $Action
  $uiStepActed = $uiStepClock.ElapsedMilliseconds
  Ui-Sync
  $uiStepSynced = $uiStepClock.ElapsedMilliseconds
  if ($script:UiStepPause -gt 0) { Start-Sleep -Milliseconds $script:UiStepPause }
  if (Ui-Crashed) { Ui-Fail "crashed during '$Name' (exit code $($script:UiProcess.ExitCode))" }
  Write-Host "ok   $Name"
  if ($script:UiTimes) {
    Write-Host ("time ${Name}: idle $uiStepIdle ms, action $($uiStepActed - $uiStepIdle) ms, " +
                "sync $($uiStepSynced - $uiStepActed) ms, pause $($uiStepClock.ElapsedMilliseconds - $uiStepSynced) ms")
  }
}

# Ui-ExpectLog "text" "description": waits for a line in the log.
function Ui-ExpectLog([string]$Text, [string]$Description, [int]$Seconds = 6) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    if ("$(Ui-LogText)".Contains($Text)) { Write-Host "ok   $Description"; return }
    Start-Sleep -Milliseconds 50
  } while ($clock.ElapsedMilliseconds -lt $Seconds * 1000)
  Ui-Fail "${Description}: '$Text' not in the log"
}

# Ui-Mark; ...; Ui-ExpectNew "text" "description" [seconds]: only lines
# logged since the mark count.
function Ui-Mark { $script:UiMark = (Ui-LogLines).Count - 1 }
function Ui-ExpectNew([string]$Text, [string]$Description, [int]$Seconds = 6) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    foreach ($line in @(Ui-NewLines)) {
      if ($line.Contains($Text)) { Write-Host "ok   $Description"; return }
    }
    Start-Sleep -Milliseconds 50
  } while ($clock.ElapsedMilliseconds -lt $Seconds * 1000)
  Ui-Fail "${Description}: '$Text' not in the log since the mark"
}

# Ui-LastMatch "regex": the first group of the last log line matching it
# (as Select-String matches: case-insensitive).
function Ui-LastMatch([string]$Pattern) {
  $regex = New-Object System.Text.RegularExpressions.Regex $Pattern, 'IgnoreCase'
  $lines = @(Ui-LogLines)
  for ($i = $lines.Count - 1; $i -ge 0; $i--) {
    $match = $regex.Match($lines[$i])
    if ($match.Success) { return $match.Groups[1].Value }
  }
  return $null
}

# Ui-MenuSkipped index: how many of the first `index` entries of the context
# menu logged last ("Context menu: a | b | c") cannot be chosen, as the
# Browser's menus log them just before it ("Context menu disabled: b").
# Windows' menus pass over them with the arrow keys, so a test that
# chooses an entry by its place presses Down that many times fewer.
function Ui-MenuSkipped([int]$Index) {
  $lines = @(Ui-LogLines)
  for ($i = $lines.Count - 1; $i -ge 0; $i--) {
    if (-not $lines[$i].StartsWith('Context menu: ')) { continue }
    $entries = @($lines[$i].Substring(14) -split ' \| ')
    $disabled = @()
    for ($j = $i - 1; $j -ge 0 -and $lines[$j].StartsWith('Context menu '); $j--) {
      if ($lines[$j].StartsWith('Context menu disabled: ')) {
        $disabled = @($lines[$j].Substring(23) -split ' \| ')
        break
      }
    }
    $skipped = 0
    for ($k = 0; $k -lt [Math]::Min($Index, $entries.Count); $k++) {
      if ($disabled -contains $entries[$k]) { $skipped++ }
    }
    return $skipped
  }
  return 0
}

# Ui-RibbonMenuRows "entries": the rows of a menu as the ribbon logs its
# entries ("A | Mirror > [Plane | Line] | B", menuEntries in
# app/framework/Ribbon.cpp), one name each ("A", "Mirror", "B"; a separator
# is "-"), the twin of ui_ribbon_menu_rows in tools/ui-test-lib.sh
# (mitcad#4010, mitcad#4017). A submenu is one row, named without its
# entries: the bracketed part after " > [" is left out, with the submenus
# nested in it, whose entries are joined by " | " too (split on every
# " | ", each of them counted as a row, and every entry below the submenu
# got too many Down presses). A caller wraps the result in @(): a menu of
# one row comes back as that one name.
function Ui-RibbonMenuRows([string]$Entries) {
  $rows = New-Object System.Collections.Generic.List[string]
  $row = New-Object System.Text.StringBuilder
  $depth = 0
  $i = 0
  while ($i -lt $Entries.Length) {
    if ([string]::CompareOrdinal($Entries, $i, ' > [', 0, 4) -eq 0) {
      $depth++
      $i += 4
    } elseif ($depth -gt 0) {
      if ($Entries[$i] -eq [char]']') { $depth-- }
      $i++
    } elseif ([string]::CompareOrdinal($Entries, $i, ' | ', 0, 3) -eq 0) {
      $rows.Add($row.ToString())
      [void]$row.Clear()
      $i += 3
    } else {
      [void]$row.Append($Entries[$i])
      $i++
    }
  }
  $rows.Add($row.ToString())
  return $rows.ToArray()
}

# Ui-RibbonMenuSkipped path row: how many of the first `row` rows (separators
# left out) of the toolbar group menu `path` logged last ("Ribbon menu
# DRAWING/CREATE: a | b | c") cannot be chosen, as the ribbon logs them just
# before it ("Ribbon menu disabled DRAWING/CREATE: b", mitcad#2446). The
# arrow keys pass over them, so a test that chooses a row by its place
# presses Down that many times fewer. Both lists are split into rows by
# Ui-RibbonMenuRows, a submenu being one row (mitcad#4017), so a disabled
# row matches its menu row by its whole name, and a disabled entry inside a
# submenu does not hide a row of the same name.
function Ui-RibbonMenuSkipped([string]$Path, [int]$Row) {
  $lines = @(Ui-LogLines)
  $menuTag = "Ribbon menu ${Path}: "
  $disabledTag = "Ribbon menu disabled ${Path}: "
  for ($i = $lines.Count - 1; $i -ge 0; $i--) {
    $at = $lines[$i].IndexOf($menuTag)
    if ($at -lt 0) { continue }
    $rows = @(Ui-RibbonMenuRows ($lines[$i].Substring($at + $menuTag.Length)) | Where-Object { $_ -ne '-' })
    $disabled = @()
    if ($i -gt 0) {
      $off = $lines[$i - 1].IndexOf($disabledTag)
      if ($off -ge 0) { $disabled = @(Ui-RibbonMenuRows ($lines[$i - 1].Substring($off + $disabledTag.Length))) }
    }
    $skipped = 0
    for ($k = 0; $k -lt [Math]::Min($Row, $rows.Count); $k++) {
      if ($disabled -contains $rows[$k]) { $skipped++ }
    }
    return $skipped
  }
  return 0
}

# Keys by name, as xdotool names them in the Linux tests.
$script:UiKeys = @{
  'Return' = 0x0D; 'Escape' = 0x1B; 'Tab' = 0x09; 'BackSpace' = 0x08; 'Delete' = 0x2E; 'space' = 0x20
  'Up' = 0x26; 'Down' = 0x28; 'Left' = 0x25; 'Right' = 0x27; 'Home' = 0x24; 'End' = 0x23
  'F2' = 0x71; 'F3' = 0x72; 'F4' = 0x73; 'F5' = 0x74; 'F6' = 0x75; 'F7' = 0x76; 'F8' = 0x77; 'F9' = 0x78; 'F11' = 0x7A; 'F12' = 0x7B
  # The context-menu key (VK_APPS; xdotool's Menu).
  'Menu' = 0x5D
}

# Ui-Key "ctrl+z" ["Return" ...]: key presses with modifiers, to the window
# that has the keyboard (Ui-FocusDialog, Ui-FocusMain).
function Ui-Key([string[]]$Keys) {
  foreach ($spec in $Keys) {
    $parts = $spec -split '\+'
    $name = $parts[-1]
    $mods = $parts[0..($parts.Count - 2)] | Where-Object { $_ }
    if ($script:UiKeys.ContainsKey($name)) { $vk = $script:UiKeys[$name] }
    elseif ($name.Length -eq 1) { $vk = [int][char]$name.ToUpperInvariant() }
    else { throw "unknown key '$name'" }
    $ctrl = $mods -contains 'ctrl'
    $shift = $mods -contains 'shift'
    $alt = $mods -contains 'alt'
    if (($ctrl -or $shift -or $alt) -and (Ui-KeyLogOn)) {
      # The modifiers stay in the keyboard state until the app has taken the
      # key: Qt reads them when it handles the key down, and while the app
      # waits for a model job (MainWindow::waitForJob), its event loop keeps
      # the input for later but answers Sync, so the modifiers went up
      # before the key was handled, and Shift+F9 became F9 under load
      # (mitcad#271).
      $from = "$(Ui-LogText)".Length
      [UiInput]::Press($script:UiTarget, $vk, $ctrl, $shift, $alt)
      if ([UiInput]::Note) { Write-Host "note: '$spec': $([UiInput]::Note)" }
      Ui-WaitKeyLogged $vk (@(@('ctrl', 'alt', 'shift') | Where-Object { $mods -contains $_ }) -join '+') $spec $from
      [UiInput]::Release($script:UiTarget, $true)
    } else {
      [UiInput]::Key($script:UiTarget, $vk, $ctrl, $shift, $alt)
      if ([UiInput]::Note) { Write-Host "note: '$spec': $([UiInput]::Note)" }
    }
    Start-Sleep -Milliseconds 60
  }
}

# Ui-KeyLogOn: whether the app logs the keys it takes (MITCAD_LOG_KEYS; an
# app before mitcad#271 does not, as an earlier release in an update test).
function Ui-KeyLogOn {
  if ($null -eq $script:UiKeyLog) {
    $script:UiKeyLog = "$(Ui-LogText)".Contains('Key log on')
  }
  return $script:UiKeyLog
}

# Ui-WaitKeyLogged vk modifiers spec from: waits (up to 60 s) for the app's
# "Key press: <key> with <modifiers> (native <vk>)" in the log after its
# first <from> characters (the log's length before the key). The same key
# with other modifiers fails the test unless the right line follows within
# 5 s (the line of a key without modifiers sent just before, which the app
# took late). A key the app never takes (one for a window a modal dialog
# blocks, which Qt drops) ends the wait with a note. Polled at 20 ms: the
# app logs the key a moment after it is posted (mitcad#870: 100 ms, and
# every line of the log split on each look, before).
function Ui-WaitKeyLogged([int]$Vk, [string]$Modifiers, [string]$Spec, [int]$From) {
  $pattern = New-Object System.Text.RegularExpressions.Regex ("(?m)Key press: \S+(?: with ([a-z+]+))? \(native $Vk\)\r?$")
  $other = $null
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while ($clock.ElapsedMilliseconds -lt 60000) {
    $text = "$(Ui-LogText)"
    # From the start of the line the log ended in before the key.
    $start = [Math]::Min([Math]::Max(0, $From), $text.Length)
    if ($start -gt 0) { $start = $text.LastIndexOf("`n", $start - 1, [StringComparison]::Ordinal) + 1 }
    for ($match = $pattern.Match($text, $start); $match.Success; $match = $match.NextMatch()) {
      if ($match.Groups[1].Value -eq $Modifiers) { return }
      if ($null -eq $other) {
        $begin = $text.LastIndexOf("`n", [Math]::Max(0, $match.Index - 1), [StringComparison]::Ordinal) + 1
        if ($match.Index -eq 0) { $begin = 0 }
        $other = $text.Substring($begin, $match.Index + $match.Length - $begin).TrimEnd("`r")
        $seen = $clock.ElapsedMilliseconds
      }
    }
    if ($null -ne $other -and $clock.ElapsedMilliseconds - $seen -gt 5000) {
      Ui-Fail ("'$Spec': the app took the key without the modifiers $Modifiers held: $other " +
               "(the keyboard state holds '$([UiInput]::Held())' now)")
    }
    # A job keeps the key for later; without one, 10 s are enough.
    if ($clock.ElapsedMilliseconds -gt 10000 -and -not (Ui-Computing)) { break }
    Start-Sleep -Milliseconds 20
  }
  Write-Host "note: '$Spec': the app did not log the key within $([int]($clock.ElapsedMilliseconds / 1000)) s"
}

function Ui-Type([string]$Text) { [UiInput]::Type($script:UiTarget, $Text, 40) }

# Mouse buttons: messages for down, up and double-click, and the key state.
$script:UiButtons = @{ 1 = @(0x201, 0x202, 0x203, 0x01); 2 = @(0x207, 0x208, 0x209, 0x10); 3 = @(0x204, 0x205, 0x206, 0x02) }

# Ui-Click x y [button]: a click at a point of the main window (the window
# coordinates the app logs).
function Ui-Click([int]$X, [int]$Y, [int]$Button = 1) {
  $b = $script:UiButtons[$Button]
  Ui-Apart $script:UiWindow $X $Y
  [UiInput]::Move($script:UiWindow, $X, $Y, 0)
  Start-Sleep -Milliseconds 80
  [UiInput]::Button($script:UiWindow, $b[0], $X, $Y, $b[3])
  Start-Sleep -Milliseconds 60
  [UiInput]::Button($script:UiWindow, $b[1], $X, $Y, 0)
}

# Ui-Apart window x y: before a press at (x, y) of the window. Qt makes a
# press within the double-click interval (Windows' 500 ms) and a few pixels
# of the last one a double-click, as Linux's ui_apart says: a press that
# near waits until the interval is over. With the steps' pause (Ui-Step)
# that never happened; a test without it clicks faster (mitcad#834).
function Ui-Apart([IntPtr]$Window, [int]$X, [int]$Y) {
  $last = $script:UiLastPress
  if ($last -and $last.Window -eq $Window -and [Math]::Abs($last.X - $X) -le 10 -and [Math]::Abs($last.Y - $Y) -le 10) {
    $wait = 550 - $last.Clock.ElapsedMilliseconds
    if ($wait -gt 0) { Start-Sleep -Milliseconds $wait }
  }
  $script:UiLastPress = @{ Window = $Window; X = $X; Y = $Y; Clock = [Diagnostics.Stopwatch]::StartNew() }
}

function Ui-DoubleClick([int]$X, [int]$Y) {
  Ui-Click $X $Y
  Start-Sleep -Milliseconds 80
  [UiInput]::Button($script:UiWindow, 0x203, $X, $Y, 1)
  # The next press there waits from this second one (Ui-Apart).
  $script:UiLastPress.Clock.Restart()
  Start-Sleep -Milliseconds 60
  [UiInput]::Button($script:UiWindow, 0x202, $X, $Y, 0)
}

# Ui-Drag x1 y1 x2 y2 [button]: a drag in steps, its press apart from a
# click there just before (Ui-Apart).
function Ui-Drag([int]$X1, [int]$Y1, [int]$X2, [int]$Y2, [int]$Button = 1) {
  $b = $script:UiButtons[$Button]
  Ui-Apart $script:UiWindow $X1 $Y1
  [UiInput]::Move($script:UiWindow, $X1, $Y1, 0)
  Start-Sleep -Milliseconds 80
  [UiInput]::Button($script:UiWindow, $b[0], $X1, $Y1, $b[3])
  for ($i = 1; $i -le 8; $i++) {
    Start-Sleep -Milliseconds 80
    [UiInput]::Move($script:UiWindow, [int]($X1 + ($X2 - $X1) * $i / 8), [int]($Y1 + ($Y2 - $Y1) * $i / 8), $b[3])
  }
  Start-Sleep -Milliseconds 300
  [UiInput]::Button($script:UiWindow, $b[1], $X2, $Y2, 0)
}

# Ui-FreeArea: x, y, width and height (window coordinates) of the part of
# the 3D view no card covers, as ui_free_area of tools/ui-test-lib.sh
# (mitcad#7356): in the Floating layout the room between the cards the app
# logged last ("Floating cards: window WxH, ... floating rows bottom B; name
# x,y wxh; ..."), as the view's own fit finds it (OcctViewer::freeArea);
# in the Docked layout the whole view.
function Ui-FreeArea {
  $area = Ui-LastMatch 'View area (\d+ \d+ \d+ \d+)'
  if (-not $area) { Ui-Fail 'the app did not log its view area' }
  $v = $area -split ' ' | ForEach-Object { [int]$_ }
  $cards = "$(Ui-LastMatch '(Floating cards: window [^\r\n]*)')"
  $size = [regex]::Match($cards, 'window (\d+)x(\d+)')
  if (-not $size.Success) { return $v }
  $w = [int]$size.Groups[1].Value
  $h = [int]$size.Groups[2].Value
  # A view smaller than the window: not the Floating layout.
  if ($v[0] -ne 0 -or $v[1] -ne 0 -or $v[2] -ne $w -or $v[3] -ne $h) { return $v }
  $left = 0
  $right = $w
  $top = 0
  $bottom = $h
  $rows = [regex]::Match($cards, 'floating rows bottom (\d+)')
  if ($rows.Success) { $top = [int]$rows.Groups[1].Value }
  foreach ($part in ($cards -split '; ' | Select-Object -Skip 1)) {
    if ($part -match '^(title|ribbon|messageBandRow)') { continue }
    $place = [regex]::Match($part, ' (\d+),(\d+) (\d+)x(\d+)$')
    if (-not $place.Success) { continue }
    $cl = [int]$place.Groups[1].Value
    $ct = [int]$place.Groups[2].Value
    $cw = [int]$place.Groups[3].Value
    $ch = [int]$place.Groups[4].Value
    if ($cw -le 0 -or $ch -le 0) { continue }
    $cr = $cl + $cw - 1
    $cb = $ct + $ch - 1
    $across = $cl -gt 24 -and $cr -lt $w - 24 -and $ct -gt $h / 2
    if ($cw -gt 0.6 * $w -or $across) {
      if ($ct + $ch / 2 -gt $h / 2) { $bottom = [Math]::Min($bottom, $ct) } else { $top = [Math]::Max($top, $cb + 1) }
    } elseif ($cl + $cw / 2 -lt $w / 2) {
      $left = [Math]::Max($left, $cr + 1)
    } else {
      $right = [Math]::Min($right, $cl)
    }
  }
  if ($right - $left -lt 0.3 * $w -or $bottom - $top -lt 0.3 * $h) { return $v }
  return @($left, $top, ($right - $left), ($bottom - $top))
}

# Ui-UnderCard x y: whether a card over the 3D view (the Floating layout),
# as the app logged them last, lies over a window point: a click there
# reaches the card, as ui_under_card of tools/ui-test-lib.sh (mitcad#7356).
# Never in the Docked layout.
function Ui-UnderCard([int]$X, [int]$Y) {
  $area = Ui-LastMatch 'View area (\d+ \d+ \d+ \d+)'
  $cards = "$(Ui-LastMatch '(Floating cards: window [^\r\n]*)')"
  $size = [regex]::Match($cards, 'window (\d+)x(\d+)')
  if (-not $size.Success) { return $false }
  if ("$area" -ne "0 0 $($size.Groups[1].Value) $($size.Groups[2].Value)") { return $false }
  foreach ($part in ($cards -split '; ' | Select-Object -Skip 1)) {
    if ($part.StartsWith('messageBandRow')) { continue }
    $place = [regex]::Match($part, ' (\d+),(\d+) (\d+)x(\d+)$')
    if (-not $place.Success) { continue }
    $left = [int]$place.Groups[1].Value
    $top = [int]$place.Groups[2].Value
    if ($X -ge $left -and $X -lt $left + [int]$place.Groups[3].Value -and
        $Y -ge $top -and $Y -lt $top + [int]$place.Groups[4].Value) { return $true }
  }
  return $false
}

# Ui-ViewAt x% y%: a point of the 3D view in percent of its size. A point
# under the Floating layout's cards is taken in percent of the room they
# leave free instead (Ui-FreeArea), as ui_view_at does on Linux
# (mitcad#7356).
function Ui-ViewAt([double]$Px, [double]$Py) {
  $area = Ui-LastMatch 'View area (\d+ \d+ \d+ \d+)'
  if (-not $area) { Ui-Fail 'the app did not log its view area' }
  $v = $area -split ' ' | ForEach-Object { [int]$_ }
  $x = [int]($v[0] + $v[2] * $Px / 100)
  $y = [int]($v[1] + $v[3] * $Py / 100)
  $f = Ui-FreeArea
  if ($x -lt $f[0] -or $x -ge $f[0] + $f[2] -or $y -lt $f[1] -or $y -ge $f[1] + $f[3]) {
    $x = [int]($f[0] + $f[2] * $Px / 100)
    $y = [int]($f[1] + $f[3] * $Py / 100)
  }
  return @($x, $y)
}

function Ui-ViewClick([double]$Px, [double]$Py, [int]$Button = 1) {
  $at = Ui-ViewAt $Px $Py
  Ui-Click $at[0] $at[1] $Button
}

# Ui-PlaceLine "text": the last line about "<text>": the one that gives its
# place ("<text> at x,y") or the one that says the thing left it ("<text>
# out of sight": a row of the browser scrolled away, folded or gone,
# BrowserPanel::logLayout; a panel's result row, a palette's button);
# $null while neither is logged.
function Ui-PlaceLine([string]$Text) {
  $log = Ui-LogText
  if (-not $log) { return $null }
  $at = [Math]::Max($log.LastIndexOf("$Text at ", [StringComparison]::Ordinal),
                    $log.LastIndexOf("$Text out of sight", [StringComparison]::Ordinal))
  if ($at -lt 0) { return $null }
  $begin = 0
  if ($at -gt 0) { $begin = $log.LastIndexOf("`n", $at - 1, [StringComparison]::Ordinal) + 1 }
  $end = $log.IndexOf("`n", $at, [StringComparison]::Ordinal)
  if ($end -lt 0) { $end = $log.Length }
  return $log.Substring($begin, $end - $begin).TrimEnd("`r")
}

# Ui-PlaceValid "text": whether the last line about "<text>" gives its
# place and not that it is out of sight (Ui-PlaceLine); false while
# neither is logged. As ui_place_valid in tools/ui-test-lib.sh.
function Ui-PlaceValid([string]$Text) {
  $line = "$(Ui-PlaceLine $Text)"
  return ($line -ne '') -and -not $line.EndsWith(' out of sight')
}

# Ui-BrowserWheel steps: wheel steps over the last row place the browser
# logged (negative: down the rows; one message, as the rows scroll by its
# whole delta), then the sync; false when no row is in sight. As
# ui_browser_wheel in tools/ui-test-lib.sh.
function Ui-BrowserWheel([int]$Steps) {
  $log = "$(Ui-LogText)"
  $row = [regex]::Match($log, '(?m)^Browser (?:eye |radio )?Root[^\r\n]* at (\d+),(\d+)\r?$', 'RightToLeft')
  if (-not $row.Success) { return $false }
  $x = [int]$row.Groups[1].Value
  $y = [int]$row.Groups[2].Value
  [UiInput]::Move($script:UiWindow, $x, $y, 0)
  Start-Sleep -Milliseconds 80
  [UiInput]::Wheel($script:UiWindow, $x, $y, $Steps)
  Ui-Sync
  return $true
}

# Ui-BrowserReveal "Browser <path>" (or "Browser eye|radio|arrow <path>"):
# the browser's rows scrolled with the wheel until that row is in sight,
# that is, until the app logs its place (it logs "... out of sight" for a
# row that scrolls away, and nothing for one below the rows in sight that
# was never shown). Down first, then up, as ui_browser_reveal in
# tools/ui-test-lib.sh: up to 16 rounds of 4 steps each way, a way given
# up at the end of the rows ("Browser scroll <n>" at its range, or 0). In
# session 0's 1024x768 desktop the browser shows few rows, and its card
# changes its height (while a sketch is edited), so a row's last place may
# be where another row is by then (mitcad#1787, mitcad#1804). Nothing when
# the row is in sight or no row is; the caller (Ui-LoggedAt) fails on a row
# still out of sight.
function Ui-BrowserReveal([string]$Text) {
  if (Ui-PlaceValid $Text) { return }
  # A place a busy app logs a moment late (mitcad#255) is waited for: the
  # sync answers once the input before it is handled and the rows laid out.
  Ui-Sync
  foreach ($steps in @(-4, 4)) {
    for ($round = 0; $round -lt 16; $round++) {
      if (Ui-PlaceValid $Text) { return }
      $log = "$(Ui-LogText)"
      $scroll = [regex]::Match($log, '(?m)^Browser scroll (\d+)\r?$', 'RightToLeft')
      $range = [regex]::Match($log, '(?m)^Browser scroll range (\d+)\r?$', 'RightToLeft')
      if ($scroll.Success -and $range.Success) {
        $value = [int]$scroll.Groups[1].Value
        if ($steps -lt 0 -and $value -ge [int]$range.Groups[1].Value) { break }
        if ($steps -gt 0 -and $value -le 0) { break }
      }
      if (-not (Ui-BrowserWheel $steps)) { return }
    }
  }
}

# Ui-LoggedAt "text": the last "<text> at x,y" place, waited for (up to
# 6 s): a busy app (other tests beside it) may log it a moment after the
# line the test waited for (mitcad#255). A row of the browser is scrolled
# into sight first (Ui-BrowserReveal); a place that "<text> out of sight"
# says the thing has left is never given: the test fails instead of
# clicking where it was, as ui_logged_at in tools/ui-test-lib.sh does
# (mitcad#1804: a double-click on a row's old place, where another row was
# by then).
function Ui-LoggedAt([string]$Text) {
  if ($Text.StartsWith('Browser ')) { Ui-BrowserReveal $Text }
  $gone = $false
  $fitted = $false
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    # "$line", not [string]$line: the .NET method gets null for the latter
    # while nothing is logged yet, and the exception ended the script (the
    # app, left running with ctest's output pipe, kept ctest waiting until
    # its time-out).
    $line = "$(Ui-PlaceLine $Text)"
    $gone = $line.EndsWith(' out of sight')
    if (-not $gone) {
      $match = [regex]::Match($line, ' at (\d+),(\d+)')
      if ($match.Success) {
        $at = @([int]$match.Groups[1].Value, [int]$match.Groups[2].Value)
        # A body's or a sketch entity's place is logged wherever it lies:
        # under a command's card that came after the fit, the view is fitted
        # once (F6) into the room the cards leave, and its new place read,
        # as on Linux (mitcad#7356).
        if (-not $fitted -and $Text -match '^(Body|Sketch entity) ' -and (Ui-UnderCard $at[0] $at[1])) {
          $fitted = $true
          Write-Host "note: '$Text' lies under a card at $($at[0]),$($at[1]); the view fitted (F6) into the room they leave"
          Ui-Key 'F6'
          $wait = [Diagnostics.Stopwatch]::StartNew()
          while ("$(Ui-PlaceLine $Text)" -eq $line -and $wait.ElapsedMilliseconds -lt 5000) { Start-Sleep -Milliseconds 100 }
          Start-Sleep -Milliseconds 300
          continue
        }
        return $at
      }
    }
    Start-Sleep -Milliseconds 50
  } while ($clock.ElapsedMilliseconds -lt $(if ($fitted) { 12000 } else { 6000 }))
  if ($gone) { Ui-Fail "'$Text' is out of sight (scrolled away, folded or gone): its last place is not clicked" }
  Ui-Fail "no place logged for '$Text'"
}

# Ui-PanelReveal "Panel <command> input <id>": a long panel scrolled, by
# wheel steps over its scroll bar, until the input's logged place is in its
# view. In session 0's 1024x768 desktop a panel can be higher than its dock
# (Timber's frame with its fasteners), and a click on a place scrolled away
# hits whatever is there instead. The panel logs its view with its places
# ("Panel <command> view y A to B, scrolled S of M, bar at x,y"; the bar
# only while it scrolls) and logs them again when it scrolls. Also a row of
# an inspection's result ("Panel <command> result <name>", mitcad#1010) and
# the places of the Measure panel's own section ("Measure Keep as
# Dimension", "Measure history row 2"), which it logs with its own; not
# its buttons, which stay in view under the page. And a 3D sketch tool's
# controls and fields ("3D sketch control Pick Normal", "3D sketch field
# radius"), which the 3D Sketch Palette logs with "3D sketch palette view y".
function Ui-PanelReveal([string]$Text) {
  # A Sketch Palette box or field ("Palette palette3dSketch"): its own
  # scroll area (Ui-PaletteReveal).
  if ($Text -match '^Palette palette\w+$') { Ui-PaletteReveal $Text; return }
  # A row's note action and value mark too ("Panel <command> action
  # purge.0", "Panel <command> mark <id>", mitcad#1440): they move with
  # their row when a row above it is laid out again.
  if ($Text -match '^Panel (.+) (input|action|mark) \S+$' -or $Text -match '^Panel (.+?) result ') { $panel = $Matches[1] }
  elseif ($Text.StartsWith('Measure ')) { $panel = 'Measure' }
  elseif ($Text.StartsWith('Placing options ')) {
    # A field of Place Component's options or its Supplier Articles, under
    # the placing inputs of the panel whose view was logged last, as
    # ui_panel_reveal does (mitcad#7356).
    if ("$(Ui-LastLineWith ' view y ')" -notmatch '^Panel (.+) view y ') { return }
    $panel = $Matches[1]
  }
  elseif ($Text -match '^3D sketch (control|field) ') { $panel = $null }
  else { return }
  $view = if ($panel) { "Panel $panel view y " } else { '3D sketch palette view y ' }
  # The places and the view of one settled layout, logged whole: the panel
  # logs its places again 50 ms after a row of it moved (CommandPanel's
  # moved check, which the sync waits for), and a place read before that
  # is where the input was (mitcad#1440). Also for a panel that does not
  # scroll.
  Ui-Sync
  for ($i = 0; $i -lt 30; $i++) {
    $line = Ui-LastLineWith $view -Start
    if ("$line" -notmatch ' view y (-?\d+) to (-?\d+), scrolled \d+ of \d+, bar at (\d+),(\d+)$') { return }
    $top = [int]$Matches[1]
    $bottom = [int]$Matches[2]
    $bar = @([int]$Matches[3], [int]$Matches[4])
    $place = Ui-LastLineWith "$Text at "
    # A place above the view is negative ("at 878,-98"): a new message
    # scrolled into view (mitcad#1884) can leave the panel's top rows there.
    if ("$place" -notmatch ' at (-?\d+),(-?\d+)' -or "$place".EndsWith('(hidden)')) { return }
    $y = [int]$Matches[2]
    $margin = 12
    if ($y -ge $top + $margin -and $y -le $bottom - $margin) { return }
    $step = if ($y -gt $bottom - $margin) { -1 } else { 1 }
    # From the last line, as Ui-Mark: the log ends with a line break, and
    # the empty piece after it is where the next line comes (skipping it
    # missed the panel's new view and waited 3 s, mitcad#834).
    $count = @(Ui-LogLines).Count - 1
    [UiInput]::Move($script:UiWindow, $bar[0], $bar[1], 0)
    Start-Sleep -Milliseconds 80
    [UiInput]::Wheel($script:UiWindow, $bar[0], $bar[1], $step)
    for ($j = 0; $j -lt 60; $j++) {
      $new = @(Ui-LogLines)
      $found = $false
      for ($n = [Math]::Max(0, $count); $n -lt $new.Count; $n++) { if ($new[$n].StartsWith($view)) { $found = $true; break } }
      if ($found) { break }
      Start-Sleep -Milliseconds 50
    }
    Ui-Sync
  }
  Ui-Fail "the panel did not scroll '$Text' into its view"
}

# Ui-PaletteReveal "Palette <name>": a Sketch Palette box or field
# ("Palette palette3dSketch") wheeled into the palette's view when its
# logged place lies outside it, as palette_click in
# tools/ui-sketch-hide-bodies-test.sh and the script runner's
# reveal-widget do. The palette's rows scroll in a view ("Palette view at
# x,y size WxH", mitcad#470, mitcad#2872) that a 1024x768 desktop's
# Docked Command panel makes shorter than them; since Point Alignment's
# row under Snap to (mitcad#4282) the 3D Sketch box lies below that view
# there, and a click on its logged place hit the Finish Sketch row
# instead. Each scroll logs the places again ("Palette scrolled to ...").
function Ui-PaletteReveal([string]$Text) {
  Ui-Sync
  for ($i = 0; $i -lt 20; $i++) {
    $view = "$(Ui-LastLineWith 'Palette view at ' -Start)"
    if ($view -notmatch '^Palette view at (-?\d+),(-?\d+) size (\d+)x(\d+)$') { return }
    $left = [int]$Matches[1]
    $top = [int]$Matches[2]
    $bottom = $top + [int]$Matches[4]
    $place = "$(Ui-PlaceLine $Text)"
    if ($place -notmatch ' at (-?\d+),(-?\d+)$') { return }
    $y = [int]$Matches[2]
    $margin = 8
    if ($y -ge $top + $margin -and $y -le $bottom - $margin) { return }
    $step = if ($y -gt $bottom - $margin) { -1 } else { 1 }
    # Near the view's left edge, over the boxes' labels: not over Dimension
    # text's drop-down or Look At on the right, which would take the wheel.
    $x = $left + 12
    $middle = $top + [int](($bottom - $top) / 2)
    # From the last line, as Ui-PanelReveal.
    $count = @(Ui-LogLines).Count - 1
    [UiInput]::Move($script:UiWindow, $x, $middle, 0)
    Start-Sleep -Milliseconds 80
    [UiInput]::Wheel($script:UiWindow, $x, $middle, $step)
    for ($j = 0; $j -lt 60; $j++) {
      $new = @(Ui-LogLines)
      $found = $false
      for ($n = [Math]::Max(0, $count); $n -lt $new.Count; $n++) { if ($new[$n].StartsWith('Palette scrolled to ')) { $found = $true; break } }
      if ($found) { break }
      Start-Sleep -Milliseconds 50
    }
    Ui-Sync
  }
  Ui-Fail "the Sketch Palette did not scroll '$Text' into its view"
}

function Ui-ClickLogged([string]$Text, [int]$Button = 1) {
  Ui-PanelReveal $Text
  $at = Ui-LoggedAt $Text
  Ui-Click $at[0] $at[1] $Button
}

# Ui-LogCount "text": how many log lines contain the text.
function Ui-LogCount([string]$Text) {
  return @(Ui-LogLines | Where-Object { $_.Contains($Text) }).Count
}

# Ui-Workspace DESIGN|MAKE|RENDER|DRAWING: the workspace (mitcad#1990)
# chosen through its selector, the toolbar panel's or the Docked tab row's
# (mitcad#2082), as ui_workspace on Linux: a click on the selector
# ("Ribbon workspace at"), then on the workspace's entry in its list
# ("Ribbon workspace entry RENDER at"); waited for until it is chosen.
function Ui-Workspace([string]$Name) {
  $menus = Ui-LogCount 'Ribbon workspace menu: '
  $chosen = Ui-LogCount "Ribbon workspace chosen: $Name"
  Ui-ClickLogged 'Ribbon workspace'
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while ((Ui-LogCount 'Ribbon workspace menu: ') -le $menus -and $clock.ElapsedMilliseconds -lt 6000) {
    Start-Sleep -Milliseconds 50
  }
  if ((Ui-LogCount 'Ribbon workspace menu: ') -le $menus) { Ui-Fail "the workspace selector's list did not open" }
  Ui-Sync
  Ui-ClickLogged "Ribbon workspace entry $Name"
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while ((Ui-LogCount "Ribbon workspace chosen: $Name") -le $chosen -and $clock.ElapsedMilliseconds -lt 6000) {
    Start-Sleep -Milliseconds 50
  }
  if ((Ui-LogCount "Ribbon workspace chosen: $Name") -le $chosen) { Ui-Fail "the workspace $Name was not chosen" }
  Ui-Sync
}

# Ui-StartPageShown: whether the Start page is shown, as logged last.
function Ui-StartPageShown {
  $last = @(Ui-LogLines | Where-Object { $_ -match '^Start page (shown|hidden)\s*$' } | Select-Object -Last 1)
  return ($last.Count -gt 0 -and $last[0] -match '^Start page shown')
}

# Ui-ClickTab TAB: a click on a workspace tab ("Ribbon tab MAKE_CNC at"), as
# ui_click_tab on Linux. In the toolbar panel (mitcad#1990) a tab of
# another workspace is out of sight ("Ribbon tab MAKE_CNC out of sight"):
# that workspace is chosen first (MAKE_PRINT's, MAKE_LASER's and MAKE_CNC's
# is Make, the other model tabs' Design);
# over the Start page the panel is hidden, and a click on the design's tab
# ("Document tab shown at") leaves the page first.
function Ui-ClickTab([string]$Tab) {
  $line = "$(Ui-PlaceLine "Ribbon tab $Tab")"
  if ($line.EndsWith(' out of sight') -and $Tab -ne 'START' -and (Ui-StartPageShown)) {
    Ui-ClickLogged 'Document tab shown'
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while ((Ui-StartPageShown) -and $clock.ElapsedMilliseconds -lt 6000) { Start-Sleep -Milliseconds 50 }
    if (Ui-StartPageShown) { Ui-Fail "the design's tab did not leave the Start page" }
    Ui-Sync
    $line = "$(Ui-PlaceLine "Ribbon tab $Tab")"
  }
  if ($line.EndsWith(' out of sight')) {
    if ($Tab -like 'MAKE_*') { Ui-Workspace 'MAKE' }
    elseif ($Tab -like 'SIMULATE_*') { Ui-Workspace 'SIMULATE' }
    else { Ui-Workspace 'DESIGN' }
  }
  Ui-ClickLogged "Ribbon tab $Tab"
}

# Ui-ClickWith "ctrl" x y: a left click with modifiers held ("ctrl",
# "shift", "ctrl+shift"), such as a Ctrl+click that adds a browser row to
# the selection; the button messages carry them too (MK_CONTROL, MK_SHIFT).
function Ui-ClickWith([string]$Modifiers, [int]$X, [int]$Y) {
  $mods = @($Modifiers -split '\+')
  $ctrl = $mods -contains 'ctrl'
  $shift = $mods -contains 'shift'
  $alt = $mods -contains 'alt'
  $held = 0
  if ($ctrl) { $held = $held -bor 0x08 }
  if ($shift) { $held = $held -bor 0x04 }
  Ui-Apart $script:UiWindow $X $Y
  [UiInput]::Hold($script:UiWindow, $ctrl, $shift, $alt)
  try {
    [UiInput]::Move($script:UiWindow, $X, $Y, $held)
    Start-Sleep -Milliseconds 80
    [UiInput]::Button($script:UiWindow, 0x201, $X, $Y, ($held -bor 0x01))
    Start-Sleep -Milliseconds 60
    [UiInput]::Button($script:UiWindow, 0x202, $X, $Y, $held)
  } finally {
    [UiInput]::Unhold($script:UiWindow)
  }
}

# Ui-WheelLogged "text" steps: wheel steps over a logged place, such as a
# panel's drop-down ("Panel Send to Slicer input format"), whose list cannot open
# in session 0: -1 (a step towards the user) chooses the next entry.
function Ui-WheelLogged([string]$Text, [int]$Steps) {
  Ui-PanelReveal $Text
  $at = Ui-LoggedAt $Text
  [UiInput]::Move($script:UiWindow, $at[0], $at[1], 0)
  Start-Sleep -Milliseconds 80
  [UiInput]::Wheel($script:UiWindow, $at[0], $at[1], $Steps)
}

function Ui-DoubleClickLogged([string]$Text) {
  Ui-PanelReveal $Text
  $at = Ui-LoggedAt $Text
  Ui-DoubleClick $at[0] $at[1]
}

# Ui-PickAt "text": where a click picks the face, edge, vertex or profile
# whose "Pick ..." line (after the last "Pick places:") contains the text.
# In the Floating layout a command's card that came after the fit may cover
# the item (the app logs only places clear of the cards): then the view is
# fitted once (F6) into the room the cards leave and the places it logs
# again are read, as on Linux (mitcad#7356).
function Ui-PickAt([string]$Text) {
  $line = "$(Ui-PickLine $Text)"
  if (-not $line -and ((Ui-FreeArea) -join ' ') -ne "$(Ui-LastMatch 'View area (\d+ \d+ \d+ \d+)')") {
    Write-Host "note: no place of '$Text' clear of the cards; the view fitted (F6) into the room they leave"
    Ui-Key 'F6'
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not $line -and $clock.ElapsedMilliseconds -lt 6000) {
      Start-Sleep -Milliseconds 200
      $line = "$(Ui-PickLine $Text)"
    }
    Start-Sleep -Milliseconds 300
    $line = "$(Ui-PickLine $Text)"
  }
  # "$line": with no line, $line is an empty result, and -notmatch on it
  # gave an empty (false) result, not true; $Matches was then null and the
  # error ended the script with the app left running (mitcad#525).
  if ("$line" -notmatch ' at (\d+),(\d+)$') { Ui-Fail "no pick place logged for '$Text'" }
  return @([int]$Matches[1], [int]$Matches[2])
}

# Ui-PickLine "text": the last "Pick ..." line with the text among the
# places logged last; nothing without one.
function Ui-PickLine([string]$Text) {
  # The lines from the last "Pick places:" one on, searched with .NET calls
  # (a pipeline over a long log's lines takes long, mitcad#870).
  $log = "$(Ui-LogText)"
  $at = $log.LastIndexOf('Pick places:', [StringComparison]::Ordinal)
  $start = if ($at -gt 0) { $log.LastIndexOf("`n", $at - 1, [StringComparison]::Ordinal) + 1 } else { 0 }
  $lines = $log.Substring($start) -split "`r?`n"
  for ($i = $lines.Count - 1; $i -ge 0; $i--) {
    if ($lines[$i].Contains('Pick ') -and $lines[$i].Contains($Text)) { return $lines[$i] }
  }
  return $null
}

# Ui-ExpectPick "text" "description" [seconds]: waits until the places logged
# since the mark have one for the text, as Ui-ExpectNew "Pick <text>" does.
# With none after two seconds, and cards over the view, the item is taken
# to lie under one that came after the fit: the view is fitted once (F6)
# into the room they leave, as Ui-PickAt does, and the wait begins again
# (mitcad#7650: in session 0's window the second shaft lay under the card).
function Ui-ExpectPick([string]$Text, [string]$Description, [int]$Seconds = 6) {
  $fitted = $false
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    if (@(Ui-NewLines | Where-Object { $_.StartsWith('Pick places:') }).Count -gt 0 -and "$(Ui-PickLine $Text)") {
      Write-Host "ok   $Description"
      return
    }
    if (-not $fitted -and $clock.ElapsedMilliseconds -gt 2000 -and
        ((Ui-FreeArea) -join ' ') -ne "$(Ui-LastMatch 'View area (\d+ \d+ \d+ \d+)')") {
      $fitted = $true
      Write-Host "note: no place of '$Text' clear of the cards; the view fitted (F6) into the room they leave"
      Ui-Key 'F6'
      $clock.Restart()
    }
    Start-Sleep -Milliseconds 50
  } while ($clock.ElapsedMilliseconds -lt $Seconds * 1000)
  Ui-Fail "${Description}: no place for '$Text' among the pick places logged since the mark"
}

function Ui-ClickPick([string]$Text) {
  $at = Ui-PickAt $Text
  Ui-Click $at[0] $at[1]
}

# Ui-CreateSketch key [plane]: Create Sketch by its shortcut (assigned with
# Ui-Init -Shortcuts), then a click on the origin plane it asks for.
function Ui-CreateSketch([string]$Key, [string]$Plane = 'xy') {
  Ui-Mark
  Ui-Key $Key
  Ui-ExpectNew 'Create Sketch: select a plane' 'Create Sketch asks for a plane' | Out-Null
  # The planes shown and their places logged, as ui_create_sketch syncs
  # (mitcad#870: a fixed 500 ms before).
  Ui-SyncOr 500
  Ui-ClickLogged "Datum $Plane"
  Ui-ExpectNew "Sketch started on $Plane" "sketch started on $Plane" | Out-Null
}

# Ui-OriginInMillimeters: the apps started after it (after Ui-Init) draw
# the design's origin as 100 mm squares centered on it (Preferences >
# Display > Origin planes: Size Model, Style Centered), as before
# mitcad#1748, for a test that clicks an origin plane or axis beside a part
# built over the origin: the default 80 px Corner squares lie in the
# positive octant, where such a part hides them. As ui_origin_in_millimeters
# in tools/ui-test-lib.sh.
function Ui-OriginInMillimeters {
  Add-Content -Encoding ascii (Join-Path $script:UiSettings 'Mitcad\Mitcad.ini') @(
    '[view]', 'originSize=model', 'originSizeMm=100', 'originStyle=centred')
}

# Ui-ShowOrigin: the Origin folder's light bulb on, unless it is already
# (mitcad#1030), as ui_show_origin does. A command's input shows the
# origin's point, axes and planes in the view only as the light bulb does
# (Create Sketch's plane pick shows the planes whatever it says), so a test
# that clicks them there ('Datum xy', 'Datum z') switches it on first.
# Works during a command too (mitcad#295); the caller's mark is kept.
function Ui-ShowOrigin {
  $state = Ui-LastMatch '(Design origin (?:hidden|shown) in the view; .*)$'
  if ("$state".EndsWith('light bulb on')) { return }
  $mark = $script:UiMark
  Ui-Mark
  Ui-Step 'show the origin (light bulb)' { Ui-ClickLogged 'Browser eye Root/Origin' }
  Ui-ExpectNew 'Visibility Root/Origin: shown' 'the origin shown by its light bulb'
  Ui-ExpectNew 'Datum xy at' 'the origin in the view'
  $script:UiMark = $mark
}

# Ui-PickOriginRow 'XY': a click on the origin's row (O, X, Y, Z, XY, XZ or
# YZ) in the browser's Origin folder, which a command's active input takes
# as it takes a click in the view, also while the origin is hidden
# (mitcad#1030), as ui_pick_origin_row does; the folder is opened first
# when its rows are folded. The view stays as it is (no light bulb
# switched). The caller's mark is kept.
function Ui-PickOriginRow([string]$Name) {
  $row = "Browser Root/Origin/$Name"
  $last = Ui-LogLines | Where-Object { $_.StartsWith("$row at ") -or $_.StartsWith("$row out of sight") } |
    Select-Object -Last 1
  if (-not "$last".StartsWith("$row at ")) {
    $mark = $script:UiMark
    Ui-Mark
    Ui-Step 'open the Origin folder'         { Ui-ClickLogged 'Browser arrow Root/Origin' }
    Ui-ExpectNew "$row at " "the origin's rows in the browser"
    $script:UiMark = $mark
  }
  Ui-Step "pick $Name in the browser"        { Ui-ClickLogged $row }
}

# Ui-StepsPannedBefore script line...: the shared steps of a test driver
# script (tools/ui-scripts/<script>) in a file of the test's own, with the
# view panned left and down before the first line that equals each given
# line; its path, for MITCAD_TEST_INPUT. In session 0's 1024x768 desktop
# the Docked top bar (mitcad#2082) leaves the view low, and a sketch's
# points in the upper right of a fitted sketch lie under the orientation
# cube, where a click turns the view instead (the middle drag pans with
# the middle-pan navigation; Linux and macOS have the room).
function Ui-StepsPannedBefore([string]$Script, [string[]]$Lines) {
  # Read and written as UTF-8 without a byte order mark, as the driver reads
  # it: Windows PowerShell's Get-Content and Set-Content -Encoding ascii
  # turned a step's degree sign into two question marks (0.93.0 Windows gate).
  $utf8 = New-Object System.Text.UTF8Encoding $false
  $steps = [IO.File]::ReadAllText((Join-Path $PSScriptRoot "ui-scripts/$Script"), $utf8) -replace "`r`n", "`n"
  $pan = "view-navigation middle-pan`ndrag 55 45 45 53 middle`nwait-idle`n"
  foreach ($line in $Lines) {
    $at = $steps.IndexOf("`n$line`n")
    if ($at -lt 0) { Ui-Fail "the steps of $Script have no line '$line'" }
    $steps = $steps.Substring(0, $at + 1) + $pan + $steps.Substring($at + 1)
  }
  $file = Join-Path $script:UiOut ($Script -replace '\.mitcad-ui$', '-panned.mitcad-ui')
  [IO.File]::WriteAllText($file, $steps, $utf8)
  return $file
}

# Ui-SketchAt x y: the window point of a sketch point (mm), from the logged
# "Sketch view x0,y0 x1,y1 x2,y2" (sketch points (0, 0), (100, 0), (0, 100)).
function Ui-SketchAt([double]$X, [double]$Y) {
  $view = Ui-LastMatch 'Sketch view ([-0-9.,]+ [-0-9.,]+ [-0-9.,]+)'
  if (-not $view) { Ui-Fail 'the app did not log the sketch view' }
  $p = $view -split ' ' | ForEach-Object { , ($_ -split ',' | ForEach-Object { [double]::Parse($_, [Globalization.CultureInfo]::InvariantCulture) }) }
  $px = $p[0][0] + ($p[1][0] - $p[0][0]) * $X / 100 + ($p[2][0] - $p[0][0]) * $Y / 100
  $py = $p[0][1] + ($p[1][1] - $p[0][1]) * $X / 100 + ($p[2][1] - $p[0][1]) * $Y / 100
  return @([int][Math]::Round($px), [int][Math]::Round($py))
}

function Ui-SketchClick([double]$X, [double]$Y) {
  $at = Ui-SketchAt $X $Y
  Ui-Click $at[0] $at[1]
}

# Ui-TypeIn "Panel <command> input <id>" text: replaces a panel field's text.
function Ui-TypeIn([string]$Field, [string]$Text) {
  Ui-ClickLogged $Field
  # The click handled (the field has the keyboard), as ui_type_in syncs
  # (mitcad#870: a fixed 200 ms before).
  Ui-SyncOr 200
  Ui-Key 'ctrl+a'
  Ui-Type $Text
}

# Ui-TypePath "path": types a path into the file dialog that has the
# keyboard, in place of the name there, and accepts it with Enter once the
# app has handled the typing (its completer too).
function Ui-TypePath([string]$Path) {
  Ui-Key 'ctrl+a'
  Ui-Type $Path
  Ui-SyncOr 300
  Ui-Key 'Return'
}

# Ui-Windows "title regex": the app's windows with that title, newest first.
function Ui-Windows([string]$TitlePattern) { return , [UiInput]::Windows($script:UiProcess.Id, $TitlePattern) }

# Ui-WindowTitle: the main window's title without the version after
# "MitCad" (mitcad#1209): "block.mitcad* - MitCad".
function Ui-WindowTitle { return ([UiInput]::Title($script:UiWindow) -replace ' - MitCad [^ ]+$', ' - MitCad') }

# Ui-FocusDialog "title regex" [-Except windows]: waits for a window of the
# app with that title (a dialog) and sends the keys there; Ui-FocusMain
# sends them to the main window again. Qt drops key events for a window a
# modal dialog blocks. Windows in -Except (Ui-Windows before the dialog
# opens) do not count: Qt titles a hidden window that has no title of its
# own after the application, such as the 3D view's offscreen surfaces
# ("Mitcad", the application name), so a message box (titled "MitCad") is
# best found as a new window.
#
# Neither waits a fixed time once the window is there (mitcad#870: 500 ms
# and 300 ms before), as the Linux tests' ui_focus_dialog and ui_focus_main
# sync: the dialog the keys went to before, if it is closing (a button's
# click comes a moment after its key, Qt's animateClick, and nothing is
# logged for it), is waited for until its window is gone, as long as the
# pause was at the most; then the app has handled the input before
# (Ui-Sync).
function Ui-FocusDialog([string]$TitlePattern, [IntPtr[]]$Except = @()) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  do {
    $windows = @([UiInput]::Windows($script:UiProcess.Id, $TitlePattern) | Where-Object { $Except -notcontains $_ })
    if ($windows.Count -gt 0) {
      $previous = $script:UiTarget
      $script:UiTarget = $windows[0]
      # Not a dialog that owns this one: it stays open under it.
      if ($previous -ne $script:UiWindow -and $previous -ne $windows[0] -and
          [UiInput]::Owner($windows[0]) -ne $previous) {
        Ui-WaitGone $previous 500
      }
      Ui-SyncOr 500
      return
    }
    Start-Sleep -Milliseconds 50
  } while ($clock.ElapsedMilliseconds -lt 10000)
  Ui-Fail "no window matching '$TitlePattern'"
}

function Ui-FocusMain {
  $previous = $script:UiTarget
  $script:UiTarget = $script:UiWindow
  if ($previous -ne $script:UiWindow) { Ui-WaitGone $previous 300 }
  Ui-SyncOr 300
}

# Ui-Activate: makes the main window the app's active window again. Qt
# takes a window shortcut only while its window is the active one, and
# posted input never activates a window. In session 0 a ShowWindow from the
# test (a maximize and a restore) left the app inactive with no foreground
# window, and F7 was logged but started nothing (mitcad#1016:
# "Shortcut check F7 ...: active window none", MITCAD_LOG_SHORTCUTS).
function Ui-Activate {
  [UiInput]::Note = ''
  $active = [UiInput]::Activate($script:UiWindow)
  if ([UiInput]::Note) { Write-Host "note: activating the window: $([UiInput]::Note)" }
  Ui-SyncOr 300
  if (-not $active) { Ui-Fail 'the main window could not be made the active window' }
}

# Ui-WaitGone window ms: waits until the window is gone, up to ms.
function Ui-WaitGone([IntPtr]$Window, [int]$Milliseconds) {
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while ([UiInput]::Exists($Window) -and $clock.ElapsedMilliseconds -lt $Milliseconds) { Start-Sleep -Milliseconds 20 }
}

# Ui-SyncOr ms: the app has handled the input before (Ui-Sync); an app
# without the sync (an earlier release in an update test) gets the fixed
# pause of ms instead.
function Ui-SyncOr([int]$Milliseconds) {
  Ui-Sync
  if (-not $script:UiSyncOn) { Start-Sleep -Milliseconds $Milliseconds }
}

# Ui-ExpectVolume "regex with one group" expected description [tolerance]:
# the last logged number the pattern captures equals the expected volume.
function Ui-ExpectVolume([string]$Pattern, [double]$Expected, [string]$Description, [double]$Tolerance = 1e-6) {
  $volume = $null
  $clock = [Diagnostics.Stopwatch]::StartNew()
  while ($null -eq $volume -and $clock.ElapsedMilliseconds -lt 30000) {
    $volume = Ui-LastMatch $Pattern
    if ($null -eq $volume) { Start-Sleep -Milliseconds 50 }
  }
  if ($null -eq $volume) { Ui-Fail "${Description}: no volume logged" }
  $v = [double]::Parse($volume, [Globalization.CultureInfo]::InvariantCulture)
  if ([Math]::Pow($v - $Expected, 2) -ge [Math]::Pow($Tolerance * $Expected, 2) + 1e-4) {
    Ui-Fail "${Description}: volume $v mm3, expected $Expected"
  }
  Write-Host "ok   ${Description}: $v mm3"
}

# Places a part that waits for a pick (mitcad#656: Pulley, Gear, Bearing)
# on the XY plane at the origin: a click on the plane while Place On takes
# picks, then both distances 0 in the panel.
function Ui-PlaceOnXy([string]$Command) {
  Ui-ShowOrigin
  Ui-Mark
  Ui-Step 'Place On: the XY plane' { Ui-ClickLogged 'Datum xy' }
  Ui-ExpectNew "Place ${Command}: face plane xy, " 'placed on the XY plane' 30
  $first = "Panel $Command input at_offset1"
  $second = "Panel $Command input at_offset2"
  Ui-Step 'Distance 1: 0' { Ui-TypeIn $first '0' }
  Ui-Step 'Distance 2: 0' { Ui-TypeIn $second '0' }
  Ui-ExpectNew "$Command Distance 1: 0 = 0 mm" 'Distance 1 typed' 30
  Ui-ExpectNew "$Command Distance 2: 0 = 0 mm" 'Distance 2 typed' 30
  Ui-ExpectNew "Preview ${Command}: ok" 'previewed at the origin' 30
}

# Ui-QuickAccessPlace "description" "line": in a "Floating cards: " or
# "Docked top bar: " line, the title row's one
# left group (titleQuickAccess, mitcad#2129) is there at the row's left
# end, before every other part of the row, with the menu button (titleMenu) inside it
# at its start; the document tabs (titleTabs), when they are there, follow
# it, the row's spacing (6) apart, folded or not. As ui_quick_access_place
# in tools/ui-test-lib.sh.
function Ui-QuickAccessPlace([string]$Description, [string]$Line) {
  $entries = @{}
  foreach ($entry in (($Line -replace '^[^;]*;', '') -split ';')) {
    if ($entry.Trim() -match '^(\S+) (-?\d+),(-?\d+) (\d+)x(\d+)$') {
      $entries[$Matches[1]] = @([int]$Matches[2], [int]$Matches[3], [int]$Matches[4], [int]$Matches[5])
    }
  }
  if (-not $entries.ContainsKey('titleQuickAccess')) {
    Ui-Fail "${Description}: no left group (titleQuickAccess) in the title row: '$Line'"
  }
  $group = $entries['titleQuickAccess']
  $groupEnd = $group[0] + $group[2]
  if (-not $entries.ContainsKey('titleRow') -or $group[0] - $entries['titleRow'][0] -gt 12) {
    Ui-Fail "${Description}: the left group ($($group[0])) is not at the title row's left end: '$Line'"
  }
  foreach ($name in @($entries.Keys | Where-Object { $_.StartsWith('title') })) {
    if ($name -eq 'titleRow' -or $name -eq 'titleQuickAccess' -or $name -eq 'titleMenu') { continue }
    if ($entries[$name][0] -lt $groupEnd) {
      Ui-Fail "${Description}: $name is not right of the left group (end $groupEnd): '$Line'"
    }
  }
  $menu = $entries['titleMenu']
  if ($null -eq $menu -or $menu[0] -lt $group[0] -or $menu[0] + $menu[2] -gt $groupEnd -or $menu[0] - $group[0] -gt 8) {
    Ui-Fail "${Description}: the menu button (titleMenu) is not first inside the left group: '$Line'"
  }
  if ($entries.ContainsKey('titleTabs')) {
    $gap = $entries['titleTabs'][0] - $groupEnd
    if ($gap -lt 0 -or $gap -gt 24) {
      Ui-Fail "${Description}: the document tabs ($($entries['titleTabs'][0])) do not follow the left group (end $groupEnd): '$Line'"
    }
    Write-Host "ok   ${Description}: the left group at the row's left end, the menu button first in it, the document tabs $gap px after it"
  } else {
    Write-Host "ok   ${Description}: the left group at the row's left end, the menu button first in it"
  }
}

function Ui-Finish([string]$Name) {
  # While the app is up, so that a failure has its picture.
  Ui-CheckViewEvents
  Ui-StopApp
  Write-Host "PASS: $Name"
}

# A drawing's sheet (mitcad#6207), as tools/ui-test-lib.sh's ui_sheet_place,
# ui_sheet_at and ui_sheet_from: from the app's "Drawing sheet origin x,y
# zoom z", which is not rounded, not from "Drawing sheet view", whose points
# are whole pixels.
# Ui-SheetPlace: x, y, zoom: where the sheet's (0, 0) is in the window and
# the window pixels per sheet mm.
function Ui-SheetPlace {
  $place = Ui-LastMatch 'Drawing sheet origin (-?[0-9.]+,-?[0-9.]+ zoom [0-9.]+)'
  if (-not $place) { Ui-Fail 'the app did not log the drawing''s sheet' }
  return @($place -split ',| zoom ' | ForEach-Object { [double]::Parse($_, [Globalization.CultureInfo]::InvariantCulture) })
}

# Ui-SheetAt x y: the window point of a sheet point (mm).
function Ui-SheetAt([double]$X, [double]$Y) {
  $p = Ui-SheetPlace
  return @([int][Math]::Round($p[0] + $X * $p[2]), [int][Math]::Round($p[1] - $Y * $p[2]))
}

# Ui-SheetClick x y: a click at a sheet point (mm), aimed at where the sheet
# shows it right before the press and again before the release, as the test
# driver's drawing-sheet-click: in the Floating layout a message that comes
# or fades in the band moves the fitted sheet, and a click aimed before that
# lands elsewhere on it (mitcad#7649). Then waits until the app has handled
# it (Ui-Sync).
function Ui-SheetClick([double]$X, [double]$Y) {
  Ui-Sync
  $b = $script:UiButtons[1]
  $at = Ui-SheetAt $X $Y
  Ui-Apart $script:UiWindow $at[0] $at[1]
  for ($i = 0; $i -lt 10; $i++) {
    [UiInput]::Move($script:UiWindow, $at[0], $at[1], 0)
    Start-Sleep -Milliseconds 80
    $now = Ui-SheetAt $X $Y
    if ($now[0] -eq $at[0] -and $now[1] -eq $at[1]) { break }
    $at = $now
  }
  [UiInput]::Button($script:UiWindow, $b[0], $at[0], $at[1], $b[3])
  Start-Sleep -Milliseconds 60
  $at = Ui-SheetAt $X $Y
  [UiInput]::Button($script:UiWindow, $b[1], $at[0], $at[1], 0)
  Ui-Sync
}

# Ui-SheetFrom x y dx dy: the window point dx, dy sheet mm (y up) from a
# window point (a logged place's).
function Ui-SheetFrom([double]$X, [double]$Y, [double]$Dx, [double]$Dy) {
  $p = Ui-SheetPlace
  return @([int][Math]::Round($X + $Dx * $p[2]), [int][Math]::Round($Y - $Dy * $p[2]))
}
