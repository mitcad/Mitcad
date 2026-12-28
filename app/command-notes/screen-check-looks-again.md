<!-- SPDX-License-Identifier: MIT -->
# The screen check looks again once the window is in front (mitcad#7299)

On Windows the session log's `Screen check …` line compares the screen
under the main window with the image the window drew
(`platform/windows/PresentDiagnostics.cpp`), about a second after the
window was shown, resized or maximized. Where other windows are in front,
the screen says nothing about MitCad's, and the verdict is `unknown`.

A report of a white window had only such a verdict: `unknown (other windows
cover 15 of 15 points)`, with 4 % of the screen white, while the window
itself was white all over. So another program was in front while MitCad
started, and when the user brought the window to the front nothing looked
at it again.

- **Again in front**: after an `unknown` for the windows in front, the check
  runs again a second after the window is activated: `Screen check after
  the window came to the front: not presented (the screen shows another
  image); …`. It repeats with each activation until it has a verdict.
- **Partly covered**: when more of the screen differs than the covering
  windows can account for, the verdict is `not presented (the screen shows
  another image, also beside the windows that cover 3 of 15 points)`.
- **Whose windows**: `other programs' windows`, `other windows of MitCad` or
  both. No names or titles are logged.

The decision is `platform/ScreenVerdict.hpp`, tested on every platform by
app.unit `screen_verdict.cpp`.
