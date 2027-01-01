<!-- SPDX-License-Identifier: MIT -->
# A slow start: its time, the splash screen and a second start (mitcad#8097)

Before the first window shows, MitCad builds all of it and opens a launch
file. On a slow computer nothing was on the screen meanwhile, and people
started MitCad a second time (GitHub mitcad/Mitcad#2110).

**Where the time goes** (`app/framework/StartupTimes`): one line in the log at
the first presented window, from the process's own start as the system tells
it: `Start-up: first window after 1240 ms: before QApplication 60 ms,
QApplication 180 ms, graphics check 40 ms, settings and style 90 ms, splash
screen 30 ms, window 700 ms, launch file 0 ms, Start page 60 ms, present
80 ms`. The parts follow each other in `runApplication` (`app/main.cpp`) and
add up to the whole. A launch file's own `Open …` line divides its part
further. An interactive start keeps the whole in `start/firstWindowMs`, which
is neither synced nor exported.

**What waits for the first window**: the two windows of Command Search and
Recent Commands (`MainWindow::makeCommandSearches`, once the window shows or
at their first use), and the removal of old web browser components and of the
component browser's left downloads (on a pool thread after `present`).

**The splash screen** (`app/framework/StartupSplash`): the icon and
"Starting MitCad…", shown before the first `WindowManager::createWindow` when
the previous interactive start took over 1 s or there was none, and
**Preferences › General › Show splash screen at startup**
(`documents/showSplash`, on by default) is on. It has no shortest time and
goes right after the first `WindowManager::present`, or with
`runApplication` when the start ends early. While a dialog of the start is
open the splash is hidden, so it covers none. Screenshot, headless,
`--write-layout` and check runs have none, nor have test runs, unless
`MITCAD_TEST_SPLASH=1`. The log says `Splash screen: shown`, `closed` or
`not shown (<why>)`.

**A second start** (`app/cloud/StartupHandover`): the MitCad that starts holds
a lock file and answers on a local socket named by the links socket's key
(`links::startSocketName`), on a thread, as its UI thread builds the window.
A start without any argument that finds the lock held hands over and ends
with 0; the starting MitCad brings its splash, or its window, to the front.
The socket and the lock go when the first window is presented: from then on,
and for a start with any argument, every start is a MitCad of its own.
Links keep their own socket (`LinkReceiver`). The log says `Start: handed over
to the MitCad that is starting` in the second and `Start: a later start handed
over` in the first. `MITCAD_TEST_START_HOLD=1` holds the UI thread until a
later start handed over, for the test.

Tests: the unit test `startup` and `tools/ui-start-splash-test.sh`.
