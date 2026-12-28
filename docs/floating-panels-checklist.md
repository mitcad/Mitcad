# Floating Browser and Command panels on a second monitor: checklist

A manual test of the Docked layout's floating Browser and Command panels
as windows the system tiles (mitcad#3259, app/COMMANDS.md "Floating panels
the system tiles"; mitcad#3437). It needs a desktop with two monitors.
The unit tests (`app/tests/floating_panel_window.cpp`,
`app/tests/floating_panel_screens.cpp`) cover the window flags, the
shortcuts and the rule that keeps a place, not the system's tiling.
Run the check on each window system that offers tiling:

| System | How MitCad runs there |
|---|---|
| GNOME on X11 | `xcb` |
| GNOME on Wayland | `xcb` through XWayland (the default); once more with `MITCAD_WAYLAND=1` (native Wayland) |
| KDE Plasma (Wayland session) | `xcb` through XWayland; once more with `MITCAD_WAYLAND=1` |
| Windows 11 | Snap (Win + arrows, the snap layouts on the maximize button, dragging to an edge) |
| macOS 15 or later | the green button's tiles, Window › Move & Resize, dragging to an edge |

For each run, write down the system, its version, the two monitors'
resolutions and scale factors, which monitor is the primary, and the
MitCad version. A visible run needs the owner's yes on that machine.

## Before the run

- Preferences › Appearance › Layout: **Docked**. Restart if it asks.
- Preferences › Appearance › Restore Default Layout, so that no earlier
  arrangement is in the way.
- Open a design with a few features, so that the Browser has rows.
- Help › Open Log Folder: the newest `session-….log` is this run's.
  Lines to look for:
  - `Floating panel browserDock: a window of the system's own` (and
    `commandDock`): the panel became a system window;
  - `Dock state saved: …` at quit: each floating panel's frame and its
    screen (`browserDock floating 1920,47 640x977 on <screen>`);
  - `Dock state restored: …` at the next start: the same, or
    `browserDock docked: screen gone` (its screen not connected), or
    `browserDock docked: off its screen at x,y wxh` (its screen connected,
    the kept frame not within its free area).

## Tiling on the second monitor

Float the Browser with the Float button on its title row and drag it,
by the system's title bar, onto the second monitor. Do the same with the
Command panel (start Extrude so that it has fields). Then for each panel:

- [ ] It has the system's title bar (with the panel's name), the
      maximize and close buttons, no minimize button. Its own title row
      below shows the design's dot and name, the Float button and the ×.
- [ ] Left half and right half of the second monitor (the system's
      shortcut or a drag to the edge): it fills that half.
- [ ] A quarter (where the system offers corners: GNOME with an
      extension or not at all, KDE, Windows, macOS): it fills that corner.
- [ ] Maximize (the button, a double click on the title bar, the
      system's shortcut): it fills the second monitor, not the first;
      maximize again brings back its size.
- [ ] Resizing at each of its four borders and corners works, also while
      it is tiled (the system's rules for a tiled window apply).
- [ ] Moving it back to the first monitor and tiling it there works the
      same way.
- [ ] Two panels tiled side by side on the second monitor (the Browser
      left, the Command panel right) do not overlap.
- [ ] macOS: the green button's full screen puts the panel on a space of
      its own; leaving it brings it back.

## Working while tiled

With both panels tiled on the second monitor:

- [ ] Clicking a row in the Browser selects it in the view on the first
      monitor; Ctrl (Cmd) + click adds to the selection.
- [ ] Renaming a row (F2 or a double click) and typing in it works.
- [ ] In the Command panel of an open Extrude, typing a distance, Tab to
      the next field and Enter (OK) work.
- [ ] While a panel has the keyboard (click into it first), the main
      window's shortcuts work: Ctrl+Z / Ctrl+Y (Cmd+Z / Cmd+Shift+Z) undo
      and redo, Ctrl+S saves, a command's own key (for example E for
      Extrude, where one is set) starts it. Each runs once, not twice.
- [ ] A text field's own keys win in it: Ctrl+A, Ctrl+C, Ctrl+V and
      Delete act on its text, not on the design.
- [ ] Closing the panel with its × hides it; View › Panels › Browser (or
      Command) shows it again, at the same place and still tiled or at the
      tiled size.
- [ ] Closing it with the system's close button does the same.
- [ ] Its Float button puts it back into its dock in the main window.
      Floating it again brings it to a place on a screen; it is a system
      window again (write down whether it comes back maximized when it was
      maximized before it docked).
- [ ] Dragging its title row (inside the window) onto the main window
      docks it at that edge; dragging it out again floats it, and on the
      drop it is a system window again.
- [ ] Alt+Tab (Cmd+`) moves between the main window and the panels; the
      panels have no task bar or Dock entries of their own and stay above
      the main window.

## At the next start

- [ ] Tile the Browser to the right half of the second monitor and
      maximize the Command panel there; quit MitCad. At the
      next start both come back on the second monitor at the same places
      (as normal windows there: the system no longer counts them as tiled
      or maximized; that is expected).
- [ ] The same with a panel tiled to a quarter.
- [ ] Quit with the panels on the second monitor, disconnect that monitor
      (or turn it off so that the system no longer lists it), start: both
      panels are in their docks in the main window; the log says
      `docked: screen gone`. Connect the monitor again: they stay docked
      until floated again.
- [ ] Quit with one panel on each monitor, disconnect the second: the
      panel on the first monitor stays floating at its place, the other
      one is docked.
- [ ] Native Wayland (`MITCAD_WAYLAND=1`) only: the compositor places a
      new window itself, so the panels' places at the next start are the
      system's. Write down where they come back and whether one on the
      second monitor goes back into its dock.

## Panel layouts and several designs

Captured panel layouts and the designs' colors (mitcad#3634, app/COMMANDS.md
"Panel layouts and design tags"). `tools/ui-panel-layouts-test.sh` covers
them on one Xvfb screen; these need the second monitor and a window
manager. Lines to look for: `Panel layout captured: …`,
`Panel layout '<name>' restored: …`, `Design panel layout kept: …`,
`Design panel layout: <file> opens with its own`, `Floating panels hidden
with their design`, `Floating panels covered by the active design's: …`.

- [ ] Float the Browser and the Command panel onto the second monitor
      (tiled or not), then Preferences › Appearance › Panel layouts ›
      Capture…. Window › New Window, File › New Design and opening a saved
      design without an arrangement of its own all put both panels on the
      second monitor at the captured places.
- [ ] The floated Browser, Command panel and Timeline use the panel's
      name as the system title. Their title rows show the design's name
      and the same color dot as the design's tab. The Timeline's row is
      above the content when floated and returns to a strip at the left
      when docked. Two designs open as tabs
      have two colors; Tab Color in a tab's menu changes the dot on the
      tab and on its floating panels at once. Save As under a new name
      updates the design name in the rows at once, as on the tab (mitcad#4330).
- [ ] With two designs as tabs, each with its floating panels on the
      second monitor: switching tabs shows the chosen design's panels at
      their places and hides the other's; the system's tiling of the
      shown panels is kept.
- [ ] With designs in separate windows (Preferences › General › Open
      designs in: Windows) whose floating panels lie at the same place:
      the active design's panels are shown, the other's are hidden; a
      panel of the other design elsewhere on the screen stays shown.
      Activating the other window swaps them.
- [ ] Close a saved design whose panels were moved away from the default
      capture, reopen it: its panels come back where they were. Put them
      back with Apply, close and reopen: the default again (the log says
      `its own forgotten`).
- [ ] No panel layout captured (mitcad#3900): float the Browser and the
      Command panel onto the second monitor with a design open, then File ›
      New Design, open a saved design, Open Beside and Window › New Window
      in turn. Each new design shows both panels on the second monitor at
      the same places, View › Panels › Browser and Command checked, with no
      trip through View › Panels; a panel closed with its × stays closed.
      Choosing the older design's tab shows its panels there and hides the
      new one's; choosing the new tab again swaps them back.
- [ ] The same with the second monitor unplugged before File › New
      Design: none of the new design's panels is off screen. Each is where
      the system moved the older design's panel on the monitor still
      connected, or docked (`<panel> docked: screen gone`) where its place
      is not wholly on a connected screen.
- [ ] Quit with the default capture's panels on the second monitor,
      disconnect it, start: only the panels on that monitor are docked
      (`<panel> docked: screen gone`); a panel captured on the first
      monitor stays floating.
- [ ] An update with floating panels on the second monitor (mitcad#6947,
      GitHub mitcad/Mitcad#1972; GNOME on Wayland, MitCad on XWayland, and
      an X11 session): the Browser and the Command panel floated onto the
      monitor with the top bar, their title bars just below it, the design
      window on the other. Quit and start again; then quit from the Start
      page and start again; then install an update from the Start page, and
      one with two designs open. Each time both panels float at the same
      place and size once a design is open, and `Dock state restored: …`
      has no `docked:`. Where it has one, the line after it (`Dock state:
      the screens …; the kept places …`) says why.
- [ ] The default layout with a floating panel near a top bar on the
      second monitor (mitcad#4334, GitHub mitcad/Mitcad#1495; Linux:
      GNOME on Wayland, MitCad on XWayland): the design window full screen
      on one monitor; the Browser, the Command panel and the Timeline
      floated onto the other monitor, the one with the top bar, the
      Browser's title bar just below the top bar. Capture…, Set as
      Default, close the design, File › New Design; then Apply on the
      Preferences page, and Window › New Window. Each time every panel
      shows once at its captured place (or where the system put it below
      the top bar) and stays there: the log has one `Floating panel
      <panel>: a window of the system's own` per panel and no run of
      `Window layout:` lines with the Browser at other places in turn, and
      the desktop stays responsive.
- [ ] A design closed and opened again (mitcad#4555, GitHub
      mitcad/Mitcad#1587; GNOME on Wayland, MitCad on XWayland first,
      then native Wayland and X11), with no panel layout captured and then
      with one: the Browser, the Command panel and the Timeline floated
      onto the second monitor. Start MitCad, open a recent design from the
      Start page and count MitCad's entries in the task bar (one, also
      after clicking into a panel). Close the design to the Start page and
      open the same recent design again: every panel that was shown is
      shown at its place, and View › Panels › Browser, Command and
      Timeline are checked. Minimize the main window and restore it;
      minimize a panel by the system's means if it offers one: its entry
      goes off (`Floating panel <panel>: minimized`), and turning it on
      shows the panel at once (`…: shown again after the system hid its
      window`). A panel closed with its × stays closed through a close and
      reopen, until its entry is turned on. Repeat the close and reopen a
      few times: the entries and the windows agree each time.
- [ ] The Browser floated in the app-wide arrangement and a design with a
      panel layout of its own (mitcad#4889, GitHub mitcad/Mitcad#1668;
      GNOME on Wayland, MitCad on XWayland, Docked): the main window full
      screen on the first monitor; the Browser floated onto the second
      monitor and MitCad quit and started again, so that the Browser floats
      on the Start page already; a design whose own panel layout floats the
      Browser, the Command panel and the Timeline on the second monitor.
      Open the design from the Start page, close it to the Start page, open
      it again; five times. Each time the Browser, the Command panel and
      the Timeline are shown at their saved places, View › Panels ›
      Browser, Command and Timeline checked. In the session log, after each
      reopen: no `Floating panel <panel>: minimized`, or one followed by
      `…: shown again after the system minimized it right after it was
      shown`; note any `…: a hidden state the system left on its window
      dropped` and the `WM_STATE …; _NET_WM_STATE: …` lines in the results
      (`xprop -id <window>` gives the same for a window by hand). Then
      minimize the main window and restore it: every panel that was shown
      is shown again (`… minimized it with the main window` for one the
      system had minimized on its own). A panel closed with its × stays
      closed through all of it.

## Writing the results

Per system: the table of the items above with "works / does not work /
not offered by the system", and for each item that does not work what
happened instead, with the log's `Floating panel`, `Dock state saved`,
`Dock state restored`, `Panel layout` and `Floating panels` lines of that
run.
