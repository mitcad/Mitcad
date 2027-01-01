// SPDX-License-Identifier: MIT
#pragma once

// The in-process UI test driver. Created in main() and inert unless the
// environment variable MITCAD_TEST_INPUT names a script: then it runs the
// script's steps in the application itself, one per timer tick, by
// synthesising Qt events (QKeyEvent, QMouseEvent, QWheelEvent) for the
// widgets and by triggering actions. Nothing needs the operating system's
// input: no xdotool, no Accessibility or Screen Recording permission on
// macOS, no window messages on Windows, so the same scripts run over SSH on
// every platform. (Qt::Test is not linked into the application.)
//
// Environment (besides MITCAD_TEST_INPUT=<script>):
//   MITCAD_TEST_HEADLESS=1 Qt offscreen component workflows, without a
//                          viewport (10 ms ticks, 20 ms settle by default);
//                          requires QT_QPA_PLATFORM=offscreen and --ui=qt
//   MITCAD_TEST_STEP_MS    the tick, in ms (default 50): one step, or one
//                          event of a gesture, per tick
//   MITCAD_TEST_SETTLE_MS  the pause after an input before the next step
//                          (default 250)
//   MITCAD_TEST_STEP_TIMES=1  before each step's echo and before "done", a
//                          line "TestDriver: time <s> s" with the seconds
//                          since the driver started (mitcad#5330: where a
//                          long test's time goes); the echo itself unchanged
//   MITCAD_TEST_STEP_PARTS=1  at each step's end a line "TestDriver: parts of
//                          line <n> (<step>): <part> <ms> ms[, <n> times];
//                          ..." with all its timed parts (StepTimings),
//                          however short the step and they are (mitcad#6552:
//                          a test of what a part's name says)
//   MITCAD_TEST_DRAG_WAIT_PREVIEW=1  after a drag's final move, keep its
//                          button held until a new exact preview is installed
//                          while dragging (requires MITCAD_LOG_TIMING=1);
//                          poll without blocking, fail after 6 seconds
//   MITCAD_TEST_FAILURE_PICTURE=<prefix>  on a failed step, a picture of the
//                          screen at that moment, <prefix>.fail-<line>.png
//                          (mitcad#5742): the whole screen of the display,
//                          or every visible top-level window at its place
//                          where the screen cannot be read (offscreen,
//                          Wayland; on macOS the app's own windows), PNG of
//                          at most about 300 kB (made smaller to fit),
//                          logged as "TestDriver: the screen at the failure
//                          (...): <path>" after the FAIL line. Unset,
//                          nothing is taken; a passing script takes none.
//                          The harness asks for one at a failure of its own
//                          while the script runs (a run over its time,
//                          mitcad#5743): it writes its script line into
//                          <prefix>.request, which the driver removes and
//                          answers with the same picture and log line
// The driver also reads variables for the script: ${NAME} in an argument is
// the environment variable NAME (see below).
//
// Slow steps (mitcad#5740), always, without a switch: a step that took over
// 1 s logs "TestDriver: slow step <script>:<line> (<s> s): <step>", where a
// step's time runs from its start to the next step's start (so the wait for
// the work it set going, before the next input, counts to it), to "done" or
// to the failure; a wait or expect step that ran out of its time adds
// " (reached its limit of <n> s)". The line comes before "TestDriver: done"
// and "TestDriver: FAIL", which stay the driver's last lines. For the UI
// tests' harness (tools/ui-test-lib.sh, which sets them):
//   MITCAD_TEST_SLOW_LOG   a file to which each slow step is appended too,
//                          "TestDriver<TAB><script>:<line><TAB><s><TAB>
//                          <step>[ (reached its limit of <n> s)]"
//   MITCAD_TEST_LAUNCHED_MS  when the harness started the application
//                          (milliseconds since the epoch): a first step that
//                          began over 1 s later (or a failure before any
//                          step) is a slow step "<script>:start", the
//                          application's start
//   MITCAD_TEST_LEFT_FILE  a file into which the driver writes when it ends
//                          the application (milliseconds since the epoch), for
//                          the harness's time of the application's exit
//   MITCAD_TEST_STEP_FILE  a file that holds the step in progress, "<ms
//                          since the epoch at its start><TAB><script>:<line>
//                          <TAB><step>", empty once the driver ended or
//                          stays: the harness notes it when it stops an
//                          application that still runs (a test over its time)
// The last three belong to one start: the driver takes them out of the
// environment, so that an application it starts (a restart) has none. The
// waits that run out without failing the step add their note too: the next
// input step's wait for the app still computing after 60 s (to the step
// before it, which set the work going), a sketch's places not settled, a
// walk's dialog not closed in time.
//
// What it does about the application's state: it records every log line
// (qDebug, qWarning, ...; the messages still go to the handler that was
// installed before, so stderr is as without it) and takes "Computing X
// started" and "... done in / cancelled after" to know when the model is
// busy: steps that give input wait while a job runs (as ui_wait_idle does in
// tools/ui-test-lib.sh), and steps for a window wait while a modal dialog
// has the input. A step that opens a modal dialog does not return before the
// dialog closes (its nested event loop), but the driver goes on with the next
// steps from inside that loop, which is how the script closes the dialog.
// The driver's own log lines start with "TestDriver: " and are not part of
// what `expect-log` and the others match.
//
// Exit: "TestDriver: done (<n> steps)" and exit code 0 at the end of the
// script (not with `stay`); a failed step logs "TestDriver: FAIL line <n>:
// <reason>" and exits with 1. A script that cannot be read or has a syntax
// error fails the same way before it runs anything.
//
// Where the steps are (mitcad#2173): TestDriver.cpp has the script's parser,
// the input and the common steps (keys, clicks, menus, buttons, the log,
// variables, waits, screenshots); the other steps are in area files
// (TestDriverModel.cpp, TestDriverSketch.cpp, TestDriverViewPixels.cpp, ...),
// each with its steps' specs and their chain (StepArea). The scoped check
// gives a UI test that declares TestDriver.cpp only the area files whose
// steps its scripts use (docs/development.md, "UI tests by what changed"),
// so a new step goes into the area file of its kind, its name with a
// hyphen.
//
// Test script format
// ------------------
// One step per line: a name and arguments, separated by spaces. `#` starts a
// comment (at the start of a word); blank lines are ignored. Quoting is as
// in a shell: 'single quotes' keep everything as it is (best for regular
// expressions), "double quotes" interpret only \" \\ \$, a backslash outside
// quotes escapes the next character. `${NAME}` in an argument is replaced
// when the step runs, by a variable of the script (`set`, `capture`) or else
// the environment variable NAME (an undefined one fails the step);
// `${NAME:re}` is the value escaped for a regular expression (paths);
// `\${` is a literal `${`. Regular expressions are PCRE (QRegularExpression)
// and match anywhere in a log line. Percentages are of the 3D view widget;
// coordinates that the application logs ("at x,y") are in the main window's
// logical pixels. Buttons: left (default), right, middle. Modifiers: ctrl
// (the Command key on macOS), shift, alt, meta, joined with +.
//
// Input (waits until the app computes nothing; steps for the main window
// wait while a modal dialog is open; a step's events that a job begun after
// it finds wait while the job's wait keeps the user's input back, until the
// job ends or its progress dialog shows, TestSync::InputHeld, mitcad#5991;
// the "-now" steps' do not). While a widget has grabbed the mouse
// or the keyboard (QWidget::grabMouse, grabKeyboard: Send Feedback on a
// Region's overlay, mitcad#2616), the mouse steps' events, or the keys,
// go to it, as Qt delivers the platforms' input:
//   key <key>...            a key press and release for the widget with the
//                           focus of the target window (see focus-dialog),
//                           or for the open popup menu. <key> is a portable
//                           key text: r, F6, Return, Escape, Tab, Down,
//                           ctrl+z, ctrl+shift+s, alt+r, shift (Shift
//                           alone), capslock (Caps Lock alone; the letters
//                           `type` sends stay as written), ... A key with a
//                           shortcut (a QAction, a QShortcut, a button's
//                           mnemonic) triggers it unless the focused widget
//                           takes the key as text.
//   key-down <key>          the key pressed and held: its shortcut offer and
//                           its press for the widget with the focus, no
//                           shortcut, no release (ctrl: Ctrl held alone,
//                           which hides a command's preview, mitcad#1421;
//                           alt: Alt held, delivered as the platforms do,
//                           mitcad#4101)
//   key-up <key>            its release
//   key-chord <key> <key2>  <key> pressed, then at once (in the same turn of
//   key-chord <key> wheel <x%> <y%> <notches>
//                           the event loop, before any timer) <key2> with
//                           <key>'s modifier and its shortcut, as `key`
//                           gives it, or the wheel over the view with that
//                           modifier; then <key> released (mitcad#1421:
//                           Ctrl+Z, Ctrl+S and a Ctrl+scroll while a
//                           command's preview shows)
//   type <text>             the characters as key events
//   expect-no-qt-popup     no Qt popup owns input or remains logically
//                           visible, including hidden native presenters
//   expect-clear-of-cube <object-name>  wait until that visible widget
//                           lies clear of the orientation cube's corner
//                           (mitcad#2071)
//   expect-cube-shown true|false  wait until the main window's orientation
//                           cube is shown with its Home button and Pan and
//                           Zoom in its corner, or hidden with no part of
//                           the corner shown and its place taking no click
//                           (mitcad#5428)
//   drag-cube <anchor> <dx> <dy> [handle|space [cancel]]  move the
//                           orientation cube's corner (mitcad#3347) toward
//                           that place
//                           (top-left|top-right|bottom-left|bottom-right
//                           and the offset from that corner of the free
//                           area): the pointer over the corner, a real
//                           press on its handle (the default) or on the
//                           corner with Space held, moves, with cancel Esc
//                           pressed and let go before the release
//                           (mitcad#3453), the release
//                           (and Space let go); the drop snaps as a user's;
//                           the free area as it is at each move and at the
//                           release; fails when the cube's places are
//                           logged while it is held (mitcad#7184)
//   expect-cube-place <anchor> <dx> <dy> [clamped|moved-off|kept-clear]
//                           wait until the view's place and the saved one
//                           are that place, the corner shown there (or
//                           clamped into the free area, or moved off a
//                           card, or either at its place or moved off), the
//                           Home button inside it and, away from the
//                           default place, no card over it
//   expect-widget-property <object-name> <property> <value>
//                           a Qt target widget's property as text (a
//                           size as WxH, an icon as none or set: a
//                           button's `icon`, mitcad#5569); the target
//                           window itself (a popup focused by
//                           focus-widget) by its name too
//   expect-command-enabled <id> true|false  the registered QAction's enabled
//                           state, independent of its toolbar button; a
//                           missing or ambiguous action fails the assertion
//   expect-widget-background <object-name> <#rrggbb> <tolerance>  wait until
//                           the colour covering most of the visible main
//                           window widget's area, in a grab of its window
//                           (its parents' backgrounds under it), is within
//                           the tolerance (the sum of the channels'
//                           differences); logs "TestDriver: widget
//                           background <name> #rrggbb (n of m pixels), ..."
//                           (mitcad#1245)
//   expect-widget-theme <object-name> dark|light  wait until that colour is
//                           a dark one (lightness below 128, as
//                           isDarkPalette decides) or a light one; logs
//                           "TestDriver: widget theme <name> #rrggbb (n of
//                           m pixels), lightness l: dark|light" (mitcad#1282)
//   expect-projects-layout <count>  actual Projects/Browser bounds and card
//                           slots, toolbar containment and loaded project count
//   expect-sketch-finish-layout  no title-row Finish Sketch or reserved gap;
//                           ribbon and palette retain the enabled action
//   workspace DESIGN|MAKE|RENDER|DRAWING  the toolbar panel's workspace chosen as
//                           its selector's list does (mitcad#1990); nothing
//                           without the selector (Docked, macOS)
//   show-workspace DESIGN|RENDER  that workspace shown in either layout:
//                           by the selector (Floating), else a click on its
//                           tab (RENDER, SOLID for Design; mitcad#2092)
//   ribbon-tab <tab>        a tab of the shown workspace (SIMULATE_PUMP): a
//                           click on it, or, folded into the » of a tab row
//                           too narrow for every tab, shown as the »'s entry
//                           does (mitcad#6074)
//   guide-step <json> [refused <regex>]  a tutorial's guide step (docs/
//                           tutorials.md "Guide steps") shown in the design's
//                           window, as live MCP's ui_guide shows it, without
//                           the tutorial pane (mitcad#2369, mitcad#2370; in
//                           TestDriverCommands.cpp); a step it refuses
//                           fails, unless `refused` expects the refusal,
//                           matching <regex>
//   guide-end               the guide step shown ended ("ended")
//   mcp-tool <tool> <json> [refused <regex>]  a live MCP tool (docs/mcp.md)
//                           called in the design's window with those
//                           arguments, as an agent's request reaches it
//                           without the bridge (mitcad#2587; in
//                           TestDriverCommands.cpp), once no modal dialog
//                           is open; logs "TestDriver: mcp-tool <tool>:
//                           <result>" and, for wait-log, "MCP tool run by
//                           the test: <tool>: <result>" (mitcad#2609). A
//                           refusal fails the step, unless `refused`
//                           expects it, matching <regex> ("MCP tool run by
//                           the test: <tool> refused: <words>")
//   capture-toolbar-height <var>  the toolbar's height as laid out (the
//                           Floating panel, the Docked toolbar) into ${var}
//   leave-start-page        the Start page left by a click: on the design's
//                           tab where the toolbar panel is hidden over the
//                           page (Floating on Windows and Linux,
//                           mitcad#1990), else on the SOLID tab
//   expect-ribbon-labels <label>...  actual workspace labels, including
//                           accessibility, and no all-caps group captions
//                           (but the acronyms listed in testRibbonLabels,
//                           CNC, which are the group's name). A label
//                           `tr:<English name>` is the catalogue's word for
//                           that tab, and fails when it has none; a tab
//                           whose word is the English one is written as is
//                           (mitcad#7166)
//   expect-ribbon-scroll <none|start|scrolled>  the shown Classic page's
//                           actual range, arrow state, exposure and accessibility
//   expect-design-chrome    the design in front shows its ribbon (Docked:
//                           its toolbar, the view's top below it; Floating:
//                           its group cards), its Browser and its
//                           navigation bar, each inside the window; logs
//                           "Design chrome: docked, ribbon x,y wxh, view
//                           x,y wxh, browser x,y wxh, navigation bar x,y
//                           wxh" in the window's coordinates (mitcad#1451)
//   expect-interface-size <ratio>  the window and the 3D view draw at that
//                           device pixel ratio (Preferences' Interface
//                           size, mitcad#1495), the window lies within the
//                           screen, the ribbon's captions are complete and
//                           its buttons as large as their icons, the
//                           Browser's first row as high as its icon, and a
//                           command panel shows with its OK whole and its
//                           fields as high as their text needs; logs
//                           "Interface size layout: docked, device pixel
//                           ratio 1.5, window wxh within the screen; ribbon
//                           x,y wxh (n captions, n buttons); browser x,y
//                           wxh (rows h high); command panel x,y wxh (n
//                           fields, OK whole)"; with `any` the device
//                           pixel ratio is not checked
//   expect-text-icon-size <text%> <icon%> <family|system> [<panel%>]
//                           Preferences'
//                           Text size, Icon size and Font as this run
//                           applied them (mitcad#1556): the application
//                           font in that family (system: the platform's)
//                           at the platform's point size times Text size,
//                           the Browser's icons at 18 and the ribbon's
//                           command buttons at 28 (Floating: 26) pixels
//                           times Icon size, the quick-access buttons in
//                           the tabs' row at 12 to 18 pixels times it,
//                           each button as large as its icon; logs "Text
//                           and icon size layout: font F, P pt; browser
//                           icons WxH; ribbon n buttons, icons WxH; quick
//                           access n buttons". The icons of the command
//                           panel shown, if any (required with <panel%>,
//                           Command panel icon size, mitcad#7665; without
//                           it none is chosen and they are at Icon size):
//                           its symbol at 24, its icon choices at 20, its
//                           tiles at 24 and the buttons beside its rows at
//                           16 times it, each button at least as large as
//                           its icon, whole across the panel and over no
//                           other, the page without a sideways scroll
//                           range; logs "Command panel icons: P%, symbol S,
//                           n choices, icons I"
//   collapse-card <object-name> true|false  use the card's chevron button
//   expect-setting <key> <value>     the current saved QSettings value
//   set-setting <key> <value>        saves a QSettings value (text)
//   log-settings [key...]   logs, without a check, the settings this
//                           process reads (mitcad#3940): "Settings store:
//                           native|ini <file>", "Settings status: no
//                           error|access error|format error" after a
//                           sync, and "Setting <key>: <value>|(absent)"
//   answer-save-panel <path> [seconds]  macOS: the next native save panel
//                           (Qt's Cocoa file dialog; not with
//                           --no-native-dialogs) answered with the path,
//                           its folder and name set, then Save; armed
//                           before the step that shows the panel, on a
//                           timer of AppKit's modal loop (mitcad#3940).
//                           Logs "Native save panel answered: <path>", or
//                           "Native save panel not answered: <why>" after
//                           the seconds (30), a panel shown then canceled;
//                           after Save "Native save panel closed after
//                           Save", or, still open 1 s later, its modal
//                           session ended with OK by the driver (a stop
//                           from a timer waits for an event: one is posted)
//   update-fake-offer <seconds>      the updates offer the tests' fake
//                           release from now on: MitCad 999.0.0, no
//                           request, installable, "downloaded" in that
//                           time, never installed (mitcad#1890)
//   expect-native-configuration-layout complete visible configuration
//                           controls/captions and reachable slider track/knob
//   expect-dialog-gone <title-regex> no matching Qt tool window remains visible
//   hover-logged <regex>       move to a logged control without clicking
//   hover-logged-now <regex>   the same without waiting for the model: a
//                              Timeline item while a command's preview
//                              computes (mitcad#1600)
//   tooltip-logged <regex>     move to a logged place, then the tooltip
//                              request Qt sends after the hover delay,
//                              which a posted move does not start (a
//                              value arrow's tooltip, mitcad#3833)
//   dialog-tooltip-logged <regex>  the same in the Qt dialog focus-dialog
//                              chose, at its widget under the logged point
//                              (main-window coordinates, as
//                              dialog-click-logged; mitcad#6266)
//   timeline-leave             leave the timeline and clear its preview
//   leave-widget <objectName>  the pointer leaves that widget (its viewport
//                              too): a notice's hover ends (mitcad#1327)
//   leave-widget-now <objectName>  the same without waiting for the model: a
//                              panel's note row while its preview computes
//                              (mitcad#8087)
//   hover-row <objectName> <row>  the pointer over a row (from 0) of a list
//                              by its object name: a move to the row's middle
//                              sent to the list's viewport itself (a choice's
//                              rows that paint the hovered option, mitcad#1794)
//   click-row <objectName> <row>  hover-row, then the left button pressed and
//                              released there: chooses the row as a click does
//                              (both: <row> a tree's row by its path, 0/1/2,
//                              the row among its parent's children at each
//                              level, mitcad#4647)
//   expect-timeline-hover <uids|none>  actual preview feature identifiers
//   expect-timeline-tooltip <regex>  actual visible tooltip plain text
//   timeline-tooltip-clear <feature name|marker>  that strip cell's (or the
//                              marker's) tooltip asked for as the pointer's
//                              rest asks for it, in whichever window shows
//                              the strip: it must not cover the cell, lie
//                              right above or below it, and leave every
//                              point of the cell to a click (mitcad#6004);
//                              logs "Timeline tooltip clear of <name>:
//                              above|below, <gap> px"
//   timeline-tooltip-ask <feature name|marker>  the same tooltip asked for,
//                              its place not checked: logs "Timeline tooltip
//                              asked for <name>: cell at x,y WxH in its
//                              window", for a test that reads the
//                              compositor's place of it (mitcad#6192)
//   capture-view-image <path>  save only the OCCT framebuffer
//   expect-view-image <path> same|changed  compare the actual framebuffer
//                           (a failure keeps, with
//                           MITCAD_TEST_FAILURE_PICTURE, both pictures and the
//                           changed pixels in red: fail-<line>.expected.png,
//                           .view.png and .changed.png, W-224)
//   expect-view-image-now <path> same|changed  the same without waiting for
//                           the app to be idle (mitcad#8169)
//   capture-view-pixel <var> <regex>  the OCCT framebuffer's colour
//                           (#rrggbb) where the newest "Pick places:" logs
//                           the place the regex matches, into ${var}
//                           (mitcad#1166)
//   expect-view-pixel <regex> <#rrggbb> <tolerance>  wait until that
//                           colour there is within the tolerance (the sum
//                           of the channels' differences)
//   capture-view-point-pixel <var> <x,y,z>  the OCCT framebuffer's colour
//                           where the model point is on the screen, into
//                           ${var} (mitcad#2069)
//   expect-view-point-pixel <x,y,z> blue-over-red | nearer <a> <b>  wait
//                           until that colour has its blue channel above
//                           its red, or lies nearer colour a than b (each
//                           #rrggbb or a view colour role's name)
//   capture-view-point-tint <var> <x,y,z> <beside x,y,z>  how much the
//                           OCCT framebuffer's brightness (0 to 255) where
//                           the first model point is differs from where the
//                           second is (the background beside it): what a
//                           see-through object does to what is behind it,
//                           into ${var} (mitcad#2569)
//   capture-view-edge-contrast <var> <beside x,y,z> <x,y,z>...  the
//                           contrast ratio of the line drawn through the
//                           model points with the framebuffer's colour at
//                           the first one, the background: at each point
//                           the pixel within 2 logical pixels most unlike
//                           it, the highest ratio among them into ${var}
//                           (mitcad#2569)
//   expect-colors-near <#rrggbb> <#rrggbb> <most>  two colours (captured
//                           ones as ${var}) off by at most that much, the
//                           sum of the channels' differences (mitcad#2569)
//   expect-view-line-solid <x,y,z> <x,y,z> <line colour> <other colour>
//                           wait until the OCCT framebuffer, at every device
//                           pixel the segment between the model points runs
//                           through on the screen (but 8 logical pixels at
//                           each end), or a neighbour one pixel across the
//                           line, is nearer the line's colour than the
//                           other (#rrggbb, or a view colour role's name,
//                           with ":dark" for its dark-background colour):
//                           the line solid all along, not dashed where it
//                           lost the depth test (mitcad#3035). Lone pixels
//                           pass: no run of others longer than one logical
//                           pixel and at most 2 % of them (a line and its
//                           halo at one depth may round apart); logs
//                           "TestDriver: view line solid: ...", with the
//                           line's ends on the screen, the frame's and the
//                           view's size and the camera's target
//   expect-view-line-color <x,y,z> <x,y,z> <beside x,y,z> <line colour>
//                           <other colour>  wait until the OCCT framebuffer
//                           shows the segment between the first two model
//                           points as a line in the line's colour, not the
//                           other (as expect-view-line-solid reads them),
//                           over the plain face seen at the third point:
//                           each pixel read as a colour that covers part of
//                           it over that face, so that a thin smoothed
//                           line's paler pixels count as its colour, which
//                           expect-view-line-solid may take for a grayer
//                           one; logs "TestDriver: view line color: ..."
//                           (mitcad#6972)
//   view-line-width <var> <least px> <regex>|sketch:<x>,<y> [<narrower var>]
//                           wait until the line the OCCT framebuffer shows
//                           at the view's pick point whose "Pick <kind>
//                           <owner>/<name>" the regex matches, as
//                           click-pick-offset finds it (or at a sketch
//                           point, mm), measured across it, is
//                           at least <least> logical pixels times the
//                           device pixel ratio wide (less half a pixel),
//                           and wider than ${narrower} when given; its
//                           width in device pixels into ${var} (mitcad#2063)
//   view-point-size <framebuffer px>|none|own  the marker size the renderer
//                           gets for every shown point cloud, below Point
//                           Cloud Display's one-pixel floor too; none draws
//                           no points (the frame behind them), own each
//                           cloud's size again; logs "Point cloud marker
//                           size: ..." (no driver prefix) with the GL context's
//                           point size range (mitcad#3761)
//   view-point-footprint <var> <x,y,z> [<background image>]  the device
//                           pixels within 2 of where the model point
//                           projects that differ from the background (the
//                           picture, else the median of the pixels 5 and 7
//                           away) by a contrast of 0.02 or more (channel
//                           differences over 765): their count into ${var};
//                           logs "TestDriver: view point footprint ..."
//                           with their logical count, summed contrast and
//                           peak (mitcad#3761)
//   view-image-difference <image>  logs how many of the OCCT framebuffer's
//                           pixels differ from a capture-view-image picture
//                           ("TestDriver: view image difference ...", a
//                           record, not a check; mitcad#3761)
//   capture-view-luminance <var> <x0,y0,x1,y1>  the mean relative luminance
//                           (linear light, 0 to 1) of the OCCT framebuffer's
//                           pixels inside a rectangle given in fractions of
//                           it from its top left, into ${var}; logs
//                           "TestDriver: view luminance ..." (mitcad#5172)
//   expect-view-luminance <luminance> <x0,y0,x1,y1> <percent>  wait until
//                           that mean is within the percentage of a
//                           captured one (Anaglyph 3D as bright as the mono
//                           picture, mitcad#5172)
//   expect-view-smooth <most %>  wait until, in the middle of a command's
//                           see-through preview on the screen, at most that
//                           share of the framebuffer's pixels have a step in
//                           brightness (no pattern of its triangles,
//                           mitcad#1575), counting only pixels away from the
//                           steps of the frame without the previews (lines
//                           behind them); logs "TestDriver: view smooth: ..."
//   expect-view-stepped <least %>  the same, at least that share stepped
//                           (the old double-sided look caught)
//   expect-drawn-looks <least bodies> [<least instanced copies>]  every
//                           body of the design (not a command's preview) is
//                           drawn in the color, see-through level and
//                           painted faces it asks for, read from the object
//                           that draws it, an instanced copy's from its
//                           set's; fails at once and names each body that
//                           is not (mitcad#6848). In a shaded style
//   stain-drawn-looks <regex> <#rrggbb>  the objects of the bodies whose
//                           key ("F1.b0@O1") matches given another color
//                           behind their bodies' back, for a test of the
//                           comparison (mitcad#6848)
//   expect-drawn-looks-differ <count> <regex>  exactly that many bodies
//                           are named by the comparison, each as the regex
//   expect-view-face-unstepped <picture> <x,y,z> <half> <most %>  wait
//                           until, in a square of <half> logical pixels
//                           each way round a model point's place on a
//                           selected face (clear of its boundaries, also
//                           of those shown through the body), at most that share of the
//                           frame's pixels step in brightness where the
//                           picture of the same view without the selection
//                           (capture-view-image) is flat, the real edges
//                           left out, and the frame differs from the
//                           picture there (the face filled): no pattern of
//                           the face's triangles in the selection's fill
//                           (mitcad#5809); logs "TestDriver: view face
//                           unstepped: ..."; on its failure, with
//                           MITCAD_TEST_FAILURE_PICTURE, also the view's
//                           frame (<prefix>.fail-<line>.view.png) and the
//                           square enlarged: the picture's, the frame's and
//                           its stepped pixels (<prefix>.fail-<line>.
//                           square.png, mitcad#6037)
//   preview-back-faces cull|draw  see-through previews of closed solids
//                           without their back faces (the fix) or
//                           double-sided as before it
//   expect-navigation-release      synthetic modifier/button/scroll release ordering
//   expect-navigation-gesture-state keys changed during a press, a scroll
//                           while a button is held and Qt's macOS scroll
//                           phases, the window deactivated during a drag
//                           (mitcad#1571-#1573; synthetic)
//   expect-pointer-move-navigation  keys with every button up (the Move
//                           without a click scheme): Shift + move pans, Alt
//                           orbits, Ctrl + Shift zooms up and down, without
//                           a jump as they start or end; a key change, a
//                           press and a scroll end it, other schemes and
//                           plain moves leave the camera (mitcad#2784;
//                           synthetic)
//   expect-drag-zoom         the drag bound to Zoom in the view's scheme:
//                           straight up closer, straight down away, sideways
//                           alone unchanged, an upward drag that wobbles
//                           sideways closer at every step (mitcad#1867;
//                           synthetic)
//   expect-device-scroll      wheel steps with no phase and no pixel deltas
//                           in the Trackpad scheme: from a touchpad device
//                           on xcb they pan both ways and Alt + a vertical
//                           move (axes swapped as xcb sends it) orbits
//                           vertically; from a mouse, whole and partial
//                           notches zoom (GitHub mitcad/Mitcad#381;
//                           synthetic)
//   view-navigation <scheme>  this process's view navigation, not saved:
//                           middle-pan|alt-buttons|middle-pan-f4|middle-orbit|
//                           right-orbit|trackpad|trackpad-shift|pointer-move
//   view-orbit-center model|cursor  this process's Orbit center, not saved
//                           (mitcad#1791)
//   capture-view-orbit-center <var> fixed|last  the fixed orbit center, or
//                           the point the last orbit or turn turned about,
//                           as x,y,z (waits for one)
//   expect-view-orbit-center none|<x,y,z>  no fixed center, or one there
//   space-mouse-orbit-center model|selection [object|camera|fly]  this
//                           process's 3D mouse Orbit center (and Navigation
//                           mode), not saved (mitcad#4007)
//   expect-space-mouse-pivot <x,y,z> same|away [mm]  the last 3D mouse turn
//                           turned about that point (within 0.01 mm or the
//                           mm given), or about one farther away
//   capture-space-mouse-pivot <var>  the last 3D mouse turn's center as
//                           x,y,z (waits for one)
//   capture-view-point <var> <x,y,z>  a model point's place in the view
//                           (logical pixels) as x,y
//   capture-view-place <var> <x%> <y%>  a place of the view as x,y
//   capture-view-place-point <var> <x%> <y%>  the model point at a place of
//                           the view on the plane through the camera's
//                           target, as x,y,z (mitcad#3487)
//   expect-view-point <x,y,z> <x,y> same|moved <px>  wait until the model
//                           point's place is at most (more than) that far
//                           from a captured place
//   click-view-point <x,y,z> [button] [mods]  a click at a model point's
//                           place
//   click-view-point-now <x,y,z> [button] [mods]  the same without waiting
//                           for the model: a click while a preview computes
//                           (mitcad#7526)
//   click-view-point-offset <x,y,z> <dx> <dy> [button] [mods]  a click dx
//                           logical pixels right of and dy below a model
//                           point's place (beside an outline, mitcad#3583)
//   drag-view-point <x,y,z> <dx> <dy> [button] [mods]  a drag from it
//   drag-view-points <x,y,z> <x,y,z> [button] [mods]  a drag from the first
//                           model point's place to the second's (real
//                           press, moves and release; a left one a window
//                           selection, or a command's drag on its plane:
//                           Place Component's cells, mitcad#3997)
//   drag-view-points-then-click <x,y,z> <x,y,z> <x,y,z>  a left drag from the
//                           first model point's place to the second's, and a
//                           click at the third's whose press comes right
//                           after the drag's release, before the view can
//                           draw a frame (mitcad#6244)
//   move-view-point <x,y,z> [mods]  the pointer moved there, no button
//                           held, with the keys `mods` (ctrl, shift, alt,
//                           meta joined by '+') held: the view's hover
//                           over what is there (mitcad#3467, mitcad#4873)
//   tooltip-view-point <x,y,z>  the tooltip request of a pointer resting at
//                           a model point's place (mitcad#2265)
//   drag-logged-to-view-point <regex> <x,y,z>  a drag from a logged place
//                           (a Projects panel row) to a model point's
//                           place in the view (mitcad#2428)
//   drag-logged-to-view-point-now <regex> <x,y,z>  the same without the
//                           wait for an idle model (mitcad#6373)
//   wheel-view-point <x,y,z> <notches>  the wheel at a model point's place
//                           (positive: zoom in; mitcad#2684)
//   expect-navigation-runtime      saved navigation bindings and camera gestures
//   expect-assistant-setup <mode>    isolated real setup controls and config results
//   agent-menu <row> on|off         the agent indicator's menu filled as it opens,
//                           then the checkmark of the row named so (Incoming
//                           or Outgoing connections) clicked when it differs
//                           (mitcad#1299)
//   expect-formula-builder          the open expression editor's real controls
//   open-formula-field <name>        open the editor attached to a real value field
//   expect-cell-editor-whole        the table cell's line editor with the keyboard
//                           shows its whole text: within the table, its first
//                           and last positions in sight (left of fx), or the
//                           wrapped strip under it showing it (mitcad#2179) (6 s)
//   expect-formula-token <text> <kind>  the first <text> in the open Formula
//                           Editor's formula is a token of <kind> (name,
//                           unknown, function, keyword, number, unit,
//                           operator, text, ...) and shows its colour (6 s)
//   expect-navigation-controls <mode>  default|configure|restored|reset, or
//                           lock-rotation-button: the 3D Mouse tab's button 2
//                           chosen to run Lock Rotation (mitcad#1910)
//   expect-selection-info <text-regex> [maximum-card-height] [with-create-row]
//                           idle Qt selection measurements and compact card;
//                           optionally add the visible Create row's size hint
//   click <x%> <y%> [button] [mods]
//   dblclick <x%> <y%> [button] [mods]
//   click-now <x%> <y%> [button] [mods]  a click without waiting for the
//                           model to be idle (a click while a held preview
//                           computes, hold-model-preview)
//   drag <x1%> <y1%> <x2%> <y2%> [button] [mods]     with moves between
//   wheel <x%> <y%> <notches> [mods]                 positive: away from you
//   wheel-logged <regex> <notches> [mods]  the wheel over the last place a
//                           log line matching regex has ("Panel <command>
//                           input <id> at ..."), to the widget there, as
//                           the one under the mouse (mitcad#1254); a wheel
//                           it leaves goes on to its parents, as the
//                           user's does (a button's to the card's scroll
//                           area, mitcad#1652), as for every wheel step
//   wheel-logged-now <regex> <notches> [mods]  the same without waiting for
//                           the model: while a panel's preview computes
//                           (mitcad#1407)
//   wheel-burst <x%> <y%> <notches> <count> [mods]   <count> wheel events of
//                           <notches>, one per tick (a quick burst)
//   wheel-notches <x%> <y%> <notches>...   one wheel event for each count,
//                           all in one action, before any frame (mitcad#3367)
//   trackpad-scroll <x%> <y%> <dx> <dy> <mods> [momentum]
//                           pixel scroll through the viewer's wheel handler
//   click-logged <regex> [button]       the last log line matching regex that
//                           has "at <x>,<y>" ("Datum xy at ...", "Ribbon ...
//                           at ...", "Panel <command> input <id> at ...").
//                           As every step that takes a logged place, never
//                           one that a later "<name> out of sight" withdrew:
//                           a Browser row is scrolled into sight first,
//                           anything else fails saying so (mitcad#6351)
//   dblclick-logged <regex>
//   dialog-click-logged <regex> [left] [mods]
//   dialog-dblclick-logged <regex>  logged main-window coordinates delivered
//                           to the visible Qt dialog chosen by focus-dialog;
//                           mods: ctrl adds a row to a list's selection
//                           (mitcad#6104)
//   context-menu-logged <regex> <entry|cancel|keep-open|none> a real context-menu
//                           event at the visible live Qt widget under a
//                           logged point; choose its actual Qt/AppKit menu
//                           entry; keep-open (Qt frontend, mitcad#5007):
//                           the menu stays open for the next steps
//                           (expect-popup-entries, popup, key Escape);
//                           `none` (Qt frontend, mitcad#6328): no menu is
//                           to open, nothing is chosen; expect-no-qt-popup
//                           after it checks that. A third argument
//                           `disabled` (mitcad#6386): the widget must be a
//                           disabled one (it must be enabled otherwise);
//                           any other is a model command run while the menu
//                           is open (mitcad#4158)
//   dialog-context-menu-logged <regex> <entry|cancel|none>  the same in the
//                           Qt dialog focus-dialog chose, at its widget
//                           under the logged point (main-window
//                           coordinates, as dialog-click-logged); `none`:
//                           no menu is to open, nothing is chosen (Edit
//                           Parameters' headings, mitcad#3435)
//   context-menu-key        the context menu of the widget with the focus,
//                           as the system asks for it by the Menu key; the
//                           menu stays open for the next steps
//                           (expect-popup-entries, popup, key Escape;
//                           mitcad#7264)
//   test-body-highlights none|default|opaque|no-boundaries
//                           diagnostic overlays for exactly 15 shown bodies;
//                           fixes navigation in this test process only
//   click-pick <regex>      like click-logged, among the "Pick <kind> <name>
//                           at x,y" lines after the last "Pick places:"
//   dblclick-pick <regex>   a double-click there (mitcad#4143)
//   native-viewport-click-pick <regex> the same newest pick-place batch,
//                           clicked through AppKit's actual hit-test/event
//                           path, rejecting native chrome covering the point
//   native-viewport-click-logged <regex> a dynamic viewport overlay point
//                           in MainWindow coordinates, through the same
//                           AppKit path without a pick-place batch constraint
//   expect-pick-offset <regex> <dx> <dy> <item-regex>
//                           probe fresh viewport picks plus logical pixels
//   click-pick-offset <regex> <dx> <dy> <item-regex>   probe, then click there
//   hold-pick <regex>       a left press held still where a click picks the
//                           item (probed as click-pick-offset, profiles too)
//                           until the view logs "Pick list at" (at most 3 s),
//                           then let go there (mitcad#1703)
//   hold-logged <regex>     the same press held at the place the last line
//                           matching <regex> logs ("... at x,y": a datum's
//                           "Datum xy at"; mitcad#3340)
//   capture-pick-place <name> <regex>   where a click picks the item now
//                           (probed as expect-pick-offset), into ${<name>_x}
//                           and ${<name>_y} (mitcad#3827)
//   click-at-now <x> <y> [button] [modifiers]   a click there (logical pixels
//                           of the window) without waiting for the model: a
//                           click while a job holds picking (mitcad#3827)
//   click-edge-release <index> modifier-first|button-first|key-up-moved|f4-elsewhere
//                           Cmd/Ctrl-click a fresh visible edge, releasing the
//                           modifier before or after the button, or before a
//                           one-pixel move and the button (mitcad#1571); or
//                           a plain click after F4 was pressed on the view
//                           and released elsewhere (mitcad#1573) (synthetic)
//   click-visible-face      probe fresh visible OCCT face points, click one
//                           through the viewport input path, then verify the
//                           actual shared selection contains that exact face
//   click-visible-item <kind>   the same for another kind the view picks
//                           outside commands ("profile", "edge", "vertex":
//                           SelectionItem::kindName; mitcad#1704)
//   drag-logged <from regex> <to regex> [dx] [dy]   left drag between two
//                           logged places; dx pixels right of the end, dy
//                           below it
//   drag-from <regex> <dx> <dy>         left drag from a logged place by
//                           dx, dy pixels (a manipulator's handle)
//   drag-logged-modal <from regex> <to regex> [dx] [dy]   drag-logged's
//                           press and moves; then, the button held, an
//                           application-modal dialog opens ("Test modal
//                           dialog opened while the button was held"),
//                           takes the release and closes ("Test modal
//                           dialog closed"; not "TestDriver: " lines, which
//                           wait-log does not read): a drag a long
//                           computation's progress ends (mitcad#3842)
//   dialog-drag-logged <regex> <dx1> <dy1> <dx2> <dy2>   left drag in the
//                           focused dialog from the logged place moved by
//                           dx1, dy1 to it moved by dx2, dy2 (Capture and
//                           Annotate's picture, mitcad#2011)
//   dialog-drag-between <from regex> <to regex> [dy]   left drag in the
//                           focused dialog from one logged place to
//                           another, dy pixels below it (the Parameters
//                           table's rows dragged onto rows, mitcad#4501)
//   sketch-click <x> <y> [button] [mods]   a sketch point in mm, from the
//                           logged "Sketch view" (the origin, (100, 0) and
//                           (0, 100) in window coordinates)
//   sketch-click-now <x> <y> [button] [mods]  the same without waiting for
//                           the model: a click while a read off the UI
//                           thread runs (mitcad#3826)
//   sketch-click-under-tooltip <regex> <x1> <y1> <x2> <y2>  the pointer
//                           rests on a logged place (a dimension's text)
//                           until its tooltip shows, then a left click on
//                           the sketch segment (mm) where that tooltip
//                           covers it: the rest, the move and the press at
//                           once, the press and the release to the
//                           tooltip's window when it takes the pointer, as
//                           the platform does, else to the view; logs
//                           "press under the tooltip at x,y goes to the
//                           view|tooltip (how)" (mitcad#4105)
//   click-under-tooltip <regex>|<x,y,z>  the same for any 3D view tooltip:
//                           the pointer rests on a logged place or a model
//                           point (the move and Qt's tooltip request)
//                           until its tip shows, then one left click in
//                           the tip's middle at once; on Windows the
//                           system's own hit test decides where the press
//                           goes, in session 0 the windows' order and
//                           styles (mitcad#4105)
//   sketch-dblclick <x> <y> [button] [mods]  double-click through the same
//                           viewport pointer path at a sketch coordinate
//   capture-sketch <uid> <path>   save an idle sketch's real JSON query,
//                           including solved points, curves and constraints
//   expect-sketch-dimension-clear <text regex>   visible text clear of all
//                           shown glyph bounds, with ordinary pick targets
//   expect-sketch-reveal-clear <entity>   the hover reveals the curve or
//                           point's constraints and dimensions, and each
//                           symbol and value it reveals lies wholly in the
//                           view, overlaps no other symbol or value drawn
//                           and is what a click at its middle picks
//                           (mitcad#3707)
//   expect-sketch-layouts same|new|any   the edited sketch's dimensions and
//                           symbols laid out no more since the last such
//                           step (same), again (new) or either (any, to
//                           count from here), once the view rests; those
//                           kept lie where they would be laid out now
//                           (mitcad#6625)
//   expect-sketch-dimensions-apart <text regex>   at least two dimensions'
//                           values match, and none of their drawn value
//                           boxes overlaps another (mitcad#1673)
//   expect-sketch-dimension-reach <id> moved|placed   the dimension's value
//                           drawn in the view and picked at its middle;
//                           moved: its placed value out of the view and the
//                           value drawn on its arc instead, placed: drawn
//                           where it was placed (mitcad#2809)
//   sketch-drag <x1> <y1> <x2> <y2>
//   sketch-move <x> <y> [mods]  the pointer moved there with no button held;
//                           mods (alt, shift, ...) on that move only, e.g.
//                           Alt while a tool places a point (mitcad#4101)
//   sketch-pixels click|move <x> <y> <dx> <dy>  a left click, or a move with
//                           no button held, at view pixels off the sketch
//                           point (mm), dx to the right and dy down: geometry
//                           of a size in the view at any zoom (mitcad#4283)
//   expect-sketch-field-place <field> leader|on-value|off-pointer   where a
//                           drawing tool's value field lies against the
//                           tool's preview (mitcad#4283): leader: on its
//                           value it would cross the preview's curves or
//                           points, and it is clear of them and of the
//                           pointer, with a leader to its value; on-value:
//                           clear of them and of the pointer, over its value,
//                           no leader; off-pointer: on its value it would
//                           cover the pointer, and it does not
//   sketch-beside click|dblclick|move left|right <dx> <dy>  the pointer at
//                           view pixels off the inner edge of the tallest
//                           card at that side of the view, at its middle;
//                           off the view's edge, at the view's middle,
//                           without a card there (mitcad#6950)
//   expect-sketch-value-clear <field>|editor kept-off|clear   a drawing
//                           tool's value field with its label, or the open
//                           value editor, whole in the view, off the cards
//                           over it, its whole text showing; kept-off: on
//                           its value a card or the view's edge would hide
//                           a part of it (mitcad#6950)
//   expect-sketch-field-cues <field> moved|clear|released <marks> <guides>
//                           a drawing tool's value field with so many of
//                           Point Alignment's marks and dashed guides on
//                           show (mitcad#7600): moved: on its value it would
//                           cross one, and it is off them, the preview and
//                           the pointer, over its value or with a leader to
//                           it; clear: the same wherever its value is;
//                           released: a length that lies where the preview
//                           alone puts it (0 0: no cue shows)
//   sketch-pointer press|move|release <x> <y> [mods]  separate held left-drag
//                           events; mods (shift, alt, ...) held on that event
//                           only, e.g. Shift during a drag (mitcad#1538);
//                           a press waits for the view's places, as
//                           sketch-click
//   input-on-job <label> release <x> <y>|escape  the next job <label>
//                           gets the left button's release at a sketch point
//                           (mm), or Esc, inside the event loop of its wait
//                           (mitcad#6161); the job must outlast 50 ms
//                           (MITCAD_TEST_JOB_SLEEP_MS)
//   key-after-job <label> <key>   the key pressed as the next job <label>
//                           ends, before the calls and the kept clicks'
//                           picks that waited for it (mitcad#7012)
//   drawing-sheet-pointer press|move|release <x> <y> [mods]  the same
//                           left-drag events at drawing sheet millimetres
//   drawing-sheet-move <x> <y> [mods]  the pointer moved to a drawing sheet
//                           point (mm) with no button held, mods on that
//                           move only, as sketch-move: Alt while a sheet
//                           tool follows the pointer (mitcad#4184)
//   drawing-sheet-dblclick <x> <y> [button] [mods]  a double-click at a
//                           drawing sheet point (mm): Edit Text on a
//                           drafting text (mitcad#4744)
//   drawing-sheet-drag <x1> <y1> <x2> <y2> [button] [mods]  a drag between
//                           drawing sheet points (mm) with drag's moves
//                           between; middle: the sheet's pan (mitcad#3390)
//   drawing-sheet-wheel <x> <y> <notches> [count]  <count> wheel events of
//                           <notches> at a drawing sheet point (mm), one
//                           per tick
//   drawing-sheet-context-menu <x> <y> cancel|<entry>  a context-menu
//                           event at a drawing sheet point (mm), then its
//                           entry chosen or the menu cancelled (mitcad#3651)
//   drawing-sheet-hold <x> <y>  a left press held still at a drawing sheet
//                           point (mm) until the sheet logs "Drawing pick
//                           list at" (at most 3 s), then let go there
//                           (mitcad#3175)
//   drawing-sheet-click-now <x> <y> [button] [mods]  drawing-sheet-click
//                           without waiting for the model: a click right
//                           after an annotation tool starts, while the job
//                           preparing its picks runs (mitcad#5262)
//   expect-sketch-tool-glyph <constraint>|none  the constraint symbol the
//                           active drawing tool's preview shows (horizontal,
//                           vertical, ...), or none (mitcad#5470)
//   expect-sheet-ink <png> <least> <most> <x,y> <x,y>...  the share (%)
//                           of the pixel steps along the polyline through
//                           those drawing sheet points (mm) where the
//                           picture `screenshot-widget drawingSheet` saved
//                           shows ink (a pixel within 2 logical pixels
//                           darker than the paper, grey below 160) is from
//                           <least> to <most>: a line or an arc drawn where
//                           it lies, and paper beside it (0 0); logs
//                           "TestDriver: sheet ink …" (mitcad#4734)
//   expect-drafting-ink <png> <least> <most> <x,y> <x,y>...  the same in
//                           the picture `screenshot-widget draftingCanvas`
//                           saved (the Model tab's drawing area), at
//                           points of the model space in its units; on a
//                           dark background (read at the picture's top
//                           corners) ink is what is lighter than it by 95
//                           grey levels (mitcad#5347); logs
//                           "TestDriver: drafting ink …" (mitcad#4737)
//   drafting-click <x> <y> [button] [mods], drafting-drag <x1> <y1> <x2>
//                           <y2> [button] [mods], drafting-move <x> <y>
//                           [mods]  a click, a drag and a move with no
//                           button held at points of the Model tab's
//                           drawing area, in the model space's units
//                           (mitcad#4739)
//   expect-profiles <count> inspect the actual displayed profile objects
//   type-in <regex> <text>  reveal/focus the identified panel field, select
//                           all and type through its actual frontend editor
//   qt-choice <id> <label> open a Qt combo (or a wrapper's child combo),
//                           scrolled into its panel's view first, a dialog
//                           larger than the screen moved so that the combo
//                           is on it (mitcad#6349), then click its
//                           displayed enabled popup row; a
//                           choice shown as a row of icon buttons
//                           (InputDef::choiceIcons, mitcad#4784): click
//                           its shown, enabled button of that label
//   qt-choice-now <id> <label> the same without waiting for the model to be
//                           idle (a panel's choice changed while its
//                           preview computes, mitcad#7287)
//   expect-input-text <id> <regex> check the actual Qt or AppKit field text
//   expect-choice-text <id> <regex> check the option a Qt panel choice shows
//                           (a combo's text, an icon row's pressed button)
//   expect-accessible-name <objectName> <regex>   the accessible name of a
//                           shown control in the window the steps go to
//                           (mitcad#6998)
//   expect-model-parameter <name> <value|absent> [user|model|reference]
//                           check a parameter in mm; kind defaults to user
//   model-command <JSON object> send one synthetic model mutation through
//                           the shared command path; ordinary UI assertions
//                           still use pointer/key input for the action tested
//   command <id>            trigger the command's action (objectName
//                           "command_<id>": "sketch.create", "file.export")
//   command-now <id>        the same at once, also while a job computes the
//                           model, as a key or a menu entry (mitcad#4673)
//   commands-now <id> <id>...  trigger the commands in one action, so that
//                           no timer of the first runs before the last
//                           (mitcad#8197)
//   capture-document-window <name> remember the active document's actual window
//   expect-document-frame-tabs <count> actual visible tab bar and document stack
//   expect-document-frame-order <capture>... actual stack order after tab input
//   document-tab-click <index> [left|middle] actual QTabBar press/release
//   document-tab-click-now <index> [left|middle] the same at once, also
//                           while a job computes the model
//   document-tab-drag <from> <to> real held pointer events to reorder tabs
//   document-tab-context <index> real context event; follow with popup <entry>
//   document-tab-drop <capture> <destination capture> <index> real Qt drag/drop
//                           using the source document's registered MIME handle
//   expect-document-hidden-quiet <capture> <seconds> observe no actual GL
//                           frameSwapped events for a hidden retained document
//                           (indices above are zero-based)
//   expect-document-frame-synced <index> panel|none <yes|no>... that design
//                           is the tab, the page, the drawing view, the
//                           active window and the title, a command's panel
//                           shows in it or none, and each tab's design is
//                           modified or not, in its mark too (mitcad#8175)
//   observe-document-frame-close-all observe actual accepted closes of every
//                           document and log the empty registry before natural exit
//   expect-document-frame-tab-name-whole <index>   the design's tab as wide
//                           as it asks for and its name drawn whole, waited
//                           for (6 s; mitcad#5570)
//   focus-document-window <name> activate that retained window through its host
//   focus-document-path <path> activate the already open file's actual window
//   capture-model-number <var> <query JSON> <dot.path> read a numeric result
//                           (a number in the path indexes an array)
//   capture-model-text <var> <query JSON> <dot.path> the same for a text; a
//                           path part key=value as in expect-model-text
//   expect-model-text <query JSON> <dot.path> <regex> the answer's value as
//                           text (null: "null") matches; a path part key=value
//                           takes an array's object whose key is that text
//   expect-feature-shown <feature name> yes|no the light bulb of a sketch or
//                           construction feature as the timeline query gives it
//   expect-document-cache-sharing <total bytes> actual per-document budgets
//   system-window-menu <entry> the owned macOS Window menu's actual action
//   expect-system-menu-bar <titles...> the active macOS frame's usable menus and application roles
//   expect-window-key <key> <menu> <regex> exactly one shown action of the
//                           design window has the key; it is in the menu bar's
//                           menu of that object name as filled now, whose
//                           entries (joined with " | ") match, and with the
//                           menu bar hidden it is the window's own too
//                           (mitcad#6771)
//   expect-document-windows <count> the actual process window registry's count
//   expect-document-window-gone <name> its normal close removed that document
//   expect-document-tabs <count> actual macOS NSWindow tab group membership
//   open-file <path>        open through the external-file document host
//   open-file-now <path>    use that same host while its preview owns the model
//                           (Finder or drops), including save/lock questions
//   system-open <path or link> [turn] the system's own request to open a file
//                           or a mitcad: link (a QFileOpenEvent, as macOS
//                           sends it for Finder and the Dock), on every
//                           platform; "turn": sent once the event loop turns
//                           inside a long step, as an open showing its design
//                           (BusyTurns.hpp, MITCAD_BUSY_TURN_MS=0), the step
//                           itself going on at once (mitcad#6763)
//   file-dialog save|directory <initial> [filters] [selected-filter]
//                           open a shared chooser with explicit initial state
//   menu <Top>/<Item>[/...] trigger an entry of the main window's menu bar
//                           ('&' and "..." in the names are ignored)
//   popup <entry>           choose an entry of the open popup menu (a
//                           context menu), by its text; "Sub/Item" opens
//                           the submenu Sub and chooses Item in it (also
//                           for context-menu-logged's entry); Item is
//                           looked for in the submenu Sub opened, not in
//                           whichever popup Qt reports active; "Rim: *"
//                           chooses the first entry that starts with
//                           "Rim: " when none is "Rim: *" (mitcad#1935)
//   popup-now <entry>       popup without waiting for the model: the entry
//                           chosen while a job computes it (mitcad#2500)
//   row-click <command id> [button] [mods]  the pointer's press and release
//                           on the command's row of the open menu, where
//                           popup only chooses the entry (mitcad#7828:
//                           Ctrl-click)
//   expect-popup-entries <regex>  the open popup menu's shown entries,
//                           joined with " | " ("Name (disabled)" for a
//                           disabled one, no separators), match; logs
//                           "TestDriver: popup entries: ..." (mitcad#1455)
//   expect-popup-fits       the open popup menu in one column (every shown
//                           entry at one left edge) inside its screen's
//                           available area; logs "TestDriver: popup fits:
//                           <n> rows in 1 column(s), <w> x <h> at <x>,<y>,
//                           screen area ..." (mitcad#5601)
//   expect-popup-fits <most>  the same, with at most <most> rows at its top
//                           level, separators not counted (mitcad#5781)
// The Docked layout's docks, by object name (commandDock, browserDock, ...;
// mitcad#1455, TestDriverDocks.cpp):
//   dock-title-context <dock>  a real context-menu event on the dock's
//                           title row, which opens the window's menu of
//                           its panels; follow with expect-popup-entries,
//                           popup <entry> or key Escape
//   dock-close <dock>       the pointer enters the dock's title row (its
//                           buttons show), then a click on its close button
//   expect-dock <dock> shown|hidden  wait until the dock is shown (visible,
//                           not empty, inside the window) or hidden, and
//                           the View menu's entry of its name (View ›
//                           Command for the Command dock) is checked or
//                           not; fails while the View menu has no entry
//                           for it; logs "TestDriver: dock <dock> shown,
//                           View/<name> checked"
//   expect-dock <dock> hidden-by-page  the dock hidden while its View
//                           menu entry stays checked: a page (the Start
//                           page, Render, a drawing) hides a panel whose
//                           entry is the user's choice, the Timeline
//                           (View › Panels › Timeline, mitcad#3663)
//   dock-float <dock> <x> <y> <w> <h>  the dock floated, its frame's top
//                           left x, y from the main window's screen's
//                           available area's top left, w x h large
//                           (mitcad#2070)
//   expect-dock-float <dock> <x> <y> <w> <h>  wait until the dock floats
//                           there (1 px of slack); logs "TestDriver: dock
//                           <dock> floating at x, y, wxh"
//   dock-area <dock> left|right|top|bottom  the dock docked at that area of
//                           the window, shown
//   expect-dock-area <dock> left|right|top|bottom|floating  wait until the
//                           dock is there; logs "TestDriver: dock <dock>
//                           at <area>"
//   expect-floating-docks <dock> <count>  wait until <count> floated docks
//                           of that name are in sight, of every design
//                           window and tab (mitcad#4494), or the windows
//                           of a panel of that name (the Floating
//                           layout's Timeline window, timelineWindow,
//                           mitcad#4544); logs
//                           "TestDriver: floating <dock> <n> in sight:
//                           '<title>', ..."
//   dock-float-button <dock>  the pointer enters the dock's title row, then
//                           a click on its Float button (mitcad#4368)
//   expect-dock-owned <dock>  wait until the floated dock's native window is
//                           owned by the main window's as the window system
//                           holds it (FloatingPanelWindow::systemOwnership,
//                           mitcad#4368): X11 WM_TRANSIENT_FOR the main
//                           window, _NET_WM_STATE_SKIP_TASKBAR, the type
//                           _NET_WM_WINDOW_TYPE_NORMAL; Windows GW_OWNER the
//                           main window, no WS_EX_APPWINDOW, a title bar,
//                           sizing borders, a maximize box, no
//                           WS_EX_TOOLWINDOW; fails on other platforms; logs
//                           "TestDriver: dock <dock> owned by the main
//                           window: window 0x<id>, main window 0x<id>; ..."
// The interface walked (mitcad#1473, TestDriverWalk.cpp; the command walk,
// tools/ui-command-walk.sh, which records every translation lookup in
// English, mitcad#2755, and the menus of a language's start checks,
// ui_language_start_run of tools/ui-language-lib.sh, mitcad#2793 and
// mitcad#6038):
//   walk-commands <regex> [exclude]  each command whose id matches the
//                           regex and not the exclusion, in the order of
//                           their ids: started as its button would ("Walk:
//                           command <id>", "(disabled)" when it cannot
//                           start), then closed again: its popups, dialogs
//                           and new windows closed, its panel cancelled
//                           with Esc, after its computation; fails when a
//                           command left the one open before the walk (a
//                           sketch: exclude Finish and Cancel Sketch)
//   walk-menus              every menu of the window (the menu bar's, the
//                           ribbon's and the panels' drop-downs and their
//                           submenus) filled as when it opens
//   walk-context-menus      the context menu of each row of the window's
//                           visible lists and trees, opened and closed
//   button <regex> [objectName] click a visible button whose text (without
//                           '&') matches; optional Qt objectName selects an
//                           exact control in the target window
//   button-now <regex> [objectName] the same without waiting for the model
//                           to be idle (a panel's Cancel while its preview
//                           computes, mitcad#3813)
//   native-action <id>      dispatch the native AppKit menu command
//   native-click <id>       click a native control by accessibilityIdentifier
//   native-focus <id>       focus a native control without invoking/selecting it;
//                           native.viewportHost: the embedded CAD view in it
//   native-hover <id> enter|leave send an AppKit tracking event through the
//                           control's registered hover owner
//   native-type <id> <text> replace an AppKit field editor's text
//   native-wheel <id> <notches> [mods] the mouse wheel over a native
//                           control's centre, to the AppKit view there
//                           (mitcad#1350: a value field with the keyboard
//                           steps); positive: away from you
//   native-choice <id> <title> choose a native popup item or workspace segment
//   expect-native-spanned-heading <table id> <caption regex>
//                           verify a visible full-row caption and selection
//                           policy against the shared tree, without scrolling
//   expect-native-first-row <table id> <text regex>  the first whole row in
//                           the native table's viewport, without scrolling
//   native-pointer-click <id> [<x fraction> <y fraction>]
//                           press a real, uncovered point within a control;
//                           the default point is its centre, on a checkbox
//                           or radio button the centre of its box (AppKit
//                           ignores a press on the rest of a stretched
//                           frame), and fractions outside the box and title
//                           glyphs of one fail the step
//   native-pointer-button <regex> the same at the default point of the
//                           enabled native button whose title matches
//   native-pointer-dblclick <id> two guarded native pointer clicks; the
//                           second carries AppKit's double-click count
//   native-pointer-popup <id> <choice> [capture path]
//                           open a real menu with guarded pointer events,
//                           optionally capture it while tracking, then choose
//                           its enabled action (or cancel)
//   native-pointer-choice <id> <expected-title> Up|Down... Return
//                           open the real popup by pointer, navigate its
//                           menu with key events, then verify the result
//   expect-native-color-field <id> <color|none> <words|-> placeholder|explicit [AX label]
//                           inspect actual swatch pixels and drawn placeholder
//                           text and optional accessibility label in the field
//   expect-native-duplicate-choices
//                           verify distinct values with duplicate native labels
//                           in command forms and secondary-dialog bindings
//   expect-native-widget-refresh
//                           verify production widget refresh, caption/icon
//                           modes and no property writes for unchanged values
//   expect-native-form-controls
//                           verify native icon artwork, values and disclosure;
//                           mount a synthetic disclosure command for layout checks
//   expect-native-disclosure-layout
//                           verify the mounted fixture's card height cap and
//                           scrolling to its last expanded input
//   native-toolbar-item <id> insert|remove|palette change the actual saved
//                           AppKit configuration or request a palette sample
//   expect-native-toolbar-item <id> true|false check actual toolbar membership
//   native-activate <id>    edit a native history icon or activate a model row
//   native-select <id> [shift|ctrl] select a native history icon/model row;
//                           modifiers exercise actual feature mouse input
//   native-expand <id>      expand a native outline hierarchy
//   native-click-now <id>   native click without waiting for model idleness
//   native-click-on-job <job> <id> arm one native button action on the next
//                           matching actual jobStarted while modelBusy is
//                           true, before progress-sheet/animation timing;
//                           fails if the armed job never starts
//   fail-next-recovery-command restore_command|discard_command
//                           fail one recovery job before it mutates the model;
//                           requires an idle native command session
//   expect-picking-on-job <job> probe a visible body during the next actual
//                           job: MoveTo must reject it without model reads;
//                           fails if the armed job never starts
//   pick-faces-on-job <job> two different visible faces picked one after the
//                           other, as the view reports two clicks, when the
//                           next job of that name starts; fails if it never
//                           starts (mitcad#7748).
//                           Logs "Two faces picked as <job> started: <face>
//                           then <face>"
//   native-type-now <id> <text> native edit without waiting for idleness;
//                           these exercise preview cancellation and races
//   native-key-now <key>... key input without waiting for model idleness
//   key-now <key>...       shared key input without the model-idle gate
//   qt-type-now <id> <text>... replace a visible Qt editor through actual key
//                           events in one driver turn without waiting for model idleness
//   qt-cancel-progress <job> await the actual modal Qt ComputeProgress for
//                           the newest started job and click its real Cancel
//                           button, requiring modelBusy and cancelling state
//   native-system-key <chord> / native-system-type <text> WindowServer
//                           input for this app's active file panel only;
//                           requires macOS Accessibility/event-post access
//   native-system-pointer <native-id> actual WindowServer pointer movement
//                           over a visible, uncovered control of this active
//                           app; preflight existing access, never requests it
//   native-file-state [label] log the native panel, selection and public responder state
//   native-key-event <key>... await actual AppKit activation/key focus, then
//                            send key down/up through NSApp's event dispatch
//   expect-native-application-delegate check Qt activation signals, deactivate
//                           events, Dock reopen and secure state restoration
//   native-file-name <name> edit the real native save filename value
//   native-file-directory <path> navigate AppKit chooser to existing folder
//   native-file-cancel      cancel the focused AppKit open/save panel
//                           AppKit requires actual user acceptance of its
//                           separate-process chooser; no accept verb exists.
//   native-resize <w> <h>   resize the native document content in points
//   window-resize <w> <h>   resize this test's Qt or native main window
//   window-move <x> <y>     move only this test's Qt/native document relative
//                           to its screen's visible origin
//   window-close            close this test's Qt document window as its
//                           title bar's close button does (its close event;
//                           a document frame's closes all its designs),
//                           also while a menu's own event loop runs
//                           (mitcad#3341)
//   close-document <capture> close a captured design as its tab's × does
//                           (WindowManager::closeDesign), with no input to
//                           any window: also while a design list is open
//                           (mitcad#4641) or a dialog blocks the window
//                           (mitcad#6498)
//   window-state normal|minimized|maximized|fullscreen change the document state
//   expect-window-state normal|minimized|maximized|fullscreen await its actual
//                           state (maximized: Qt windows only, mitcad#1710)
//   capture-window-state <var>  the document's state as the system has it,
//                           in the same words, into ${var}: on Windows
//                           maximized only when the system zoomed the
//                           window (Windows' session 0 does not, while Qt
//                           tells the state asked for); elsewhere Qt's
//   system-full-screen      macOS: the system's own full screen of the Qt
//                           main window toggled as Control+Command+F and the
//                           green button toggle it (NSWindow toggleFullScreen:,
//                           animated; mitcad#3150)
//   system-menu <regex>     macOS: the first enabled item of the system's
//                           menu bar whose title matches, chosen as a click
//                           chooses it ('^Settings' of the MitCad menu,
//                           which "menu" does not reach; mitcad#7289)
//   watch-active-space      macOS: from now on each switch to another Space
//                           is logged, "TestDriver: the active Space changed"
//   expect-settings-placed over|ordinary  macOS: the window focus-dialog
//                           chose and the design's window, both shown in the
//                           active Space, waited for: "over" the design in
//                           the system's full screen and the window attached
//                           above it, "ordinary" neither in full screen and
//                           the window on its own (mitcad#7289)
//   expect-viewport         check the real framebuffer dimensions against
//                           the viewport's backing scale; log GL version,
//                           logical screen size and reported refresh rate
//                           MITCAD_UI_REQUIRE_RETINA=1 additionally requires 2x
//   capture-view-target <var> record actual OCCT camera target; a glide
//                           still on its way ends first
//   expect-view-pan <before> changed|unchanged compare target in mm
//   expect-view-pan-along <from> <to> <since> same|opposite the target's
//                           move since <since> goes the way of <from> to
//                           <to> or the other way, within 45 degrees
//                           (captured targets; mitcad#1873)
//   space-mouse <tx> <ty> <tz> <rx> <ry> <rz> [ms] hold a 3D mouse's axes
//                           (the view's frame, about ±1 at full deflection)
//                           for ms (300), then release them (mitcad#951)
//   space-mouse-button <n>  press and release a 3D mouse's button n (1..32)
//   space-mouse-test-driver driver-stopped|device-closed|device-gone|back
//                           the 3DxWare runtime's stand-in on Windows
//                           (MITCAD_TEST_3DXWARE=1): its driver stops, its
//                           device closes or goes, or it is back (mitcad#5138)
//   native-move <x> <y>     frame origin relative to the main screen's visible
//                           origin; native.window.origin and native.window.size
//                           expose the frame origin and content size as text
//   native-appearance light|dark set this app's AppKit appearance and Qt
//                           palette from real system colors, leaving OS
//                           preferences untouched
//   native-pinch <x%> <y%> <delta> dispatch magnify Began/Changed/Ended through
//                           the actual native document NSWindow
//   qt-pinch <x%> <y%> <delta> send the shared viewer a QNativeGestureEvent
//                           sequence, for comparison with AppKit routing
//   native-context-menu <id> cancel|item open a real AppKit browser/history
//                           context menu; cancel or select in its tracking loop
//   native-popup <id> cancel|item click a native popup button and choose its
//                           actual tracked AppKit menu leaf
//   view-context-menu <x%> <y%> cancel|item right click the actual viewport
//                           or orientation cube, including native menu tracking;
//                           "Sub/Item" chooses an item of a submenu
//   view-context-menu-logged <regex> cancel|item right click a logged position
//   view-pointer press|move|release <x%> <y%> none|left|right|middle [mods]
//                           separate events can simulate a release lost to menus
//   pointer-frames orbit|move|drag <x1> <y1> <x2> <y2> [entity]
//                           1200 pointer moves in as many milliseconds, there and
//                           half the way back, with the orbit's keys (places in %
//                           of the view), no button or the left one (sketch mm);
//                           fails when a presented frame shows older moves than
//                           it could, or the view rests elsewhere (or sketch mode
//                           hovers another entity) than the last move asks for
//                           (mitcad#8159; MITCAD_TEST_FRAME_HOLD_MS slows the frames);
//                           logs the median time between presented frames
//   pointer-logged press|move|release <regex> none|left|right|middle [dx dy]
//                           the same at a logged place, dx, dy pixels off it:
//                           a drag held between steps (a screenshot of it under way).
//                           While a press of it is held, move and release
//                           are off the pressed place, whatever was logged
//                           since (a dragged handle logs its place anew)
//   press-moved <regex> <dx> <dy> hold|release
//                           the left button pressed at a logged place and moved
//                           dx, dy pixels in one tick, so that no slow frame
//                           between them makes it a press held still (the view's
//                           pick list, after 500 ms); then held as pointer-logged
//                           holds one, or released there: a click whose pointer
//                           moved a little
//   pointer-window <name>|design  the logged places of the pointer steps
//                           after it (hover-logged, click-logged,
//                           dblclick-logged, pointer-logged, tooltip-logged)
//                           are in the coordinates of the app's window of
//                           that object name, a panel's window of its own
//                           (the Floating layout's Timeline window,
//                           timelineWindow); waits until it is in sight.
//                           The pointer's input goes to what is at the place
//                           on the screen: a tool window of that window
//                           shown over it (a Sketch steps item list over
//                           the Timeline's own window, mitcad#5878), the
//                           window, else the design window there. `design`:
//                           the design window's coordinates again, as
//                           before any pointer-window (its panels' places
//                           are read in them). Logs "TestDriver: pointer
//                           window <name>"
//   capture-view-orientation <var> record actual camera direction and up
//   expect-view-orientation <before> changed|unchanged compare that orientation
//   expect-view-buttons none|left|right|middle inspect OCCT's actual held buttons
//   expect-selection <total> <profiles> inspect the actual shared selection
//   expect-view-projection orthographic|perspective|stereo check the actual view
//   capture-view-height <var> record the actual OCCT camera height in mm; a
//                           glide still on its way ends first
//   view-frame-box <x,y,z> <x,y,z>  the view fitted at once to the box
//                           between two model points, along its direction,
//                           in the part no card covers (as Fit frames the
//                           selection), then at rest, with the places of an
//                           active input's sketch curves logged again: what
//                           the next steps aim at lies clear of the panels
//                           on a small screen too (mitcad#6351)
//   view-scale <mm>         zoom at once so that a device pixel covers <mm>
//                           at the camera's target (mitcad#5232)
//   expect-view-zoom <before> in|out|unchanged compare actual camera height
//                           [control-before control-after] also compares
//                           its ratio with a control gesture, detecting
//                           duplicated magnification as well as lost input
//   expect-view-framed-free  the shown objects' box inside the part of the
//                           view the panels leave free and centred in it
//                           (6 s; mitcad#2684)
//   expect-native-text<id> <regex> assert native control text (6 s)
//   expect-native-accessibility <id> <regex> assert the actual visible
//                           AppKit control or model cell's VoiceOver label
//                           native.file.name/directory read the focused
//                           file panel's public filename/folder properties.
//                           native.window.title the document window's title;
//                           <popup>/items a popup's choices, "title · subtitle"
//                           joined by " | ", <popup>/item-tips their tooltips
//                           (mitcad#1358).
//   expect-native-enabled <id> true|false assert native control state (6 s)
//   expect-native-visible <id> true|false assert native document view state
//   expect-native-present <id> true|false assert document view membership, including hidden views
//   expect-native-attached <id> <anchor-id> above|below the visible control
//                           <id> of a popover lies directly above or below
//                           the document control <anchor-id> and across its
//                           centre, in screen coordinates (6 s)
//   expect-native-cube-arrows each shown orientation cube arrow's AppKit
//                           card is at its hidden Qt arrow's place, inset
//                           by 2 points: the view's place in the window
//                           plus the arrow's in the view (mitcad#1317, 6 s)
//   expect-native-qt-place <widget> above|top <native id> a visible Qt
//                           widget over the 3D view against a visible AppKit
//                           view, both in the 3D view's host: above, the
//                           widget's bottom at or above the view's top; top,
//                           both tops within a point (native.window.content:
//                           the window's content area; mitcad#1358, 6 s)
//   expect-native-style <id> <state,...> what a native table cell or label
//                           shows: error (red text, and a red fill in a
//                           cell), warning, normal, bold, regular, editable,
//                           readonly, editing, not-editing, single-line,
//                           truncated, in-view, readable-fill (opaque cell
//                           fill/text contrast >= 4.5); <table id>/<row>/<column>
//                           addresses a cell without an identifier (6 s)
//                           caption checks an NSButton's displayed single-line
//                           title mode and full native title bounds, including
//                           text-only and text-with-icon buttons (6 s)
//                           A Browser row (mitcad#1352): eye=<icon> its
//                           light bulb's artwork is that shared icon
//                           (eye, eye-half, eye-off); icon=<icon> the row's
//                           icon is it, badged-icon=<icon> it with a corner
//                           badge (a warning's); make-marker the Make tab's
//                           dot after the name, with a tooltip (logged
//                           "Native bulb <id>: <icon>", "Native row icon
//                           <id>: <icon>", "Native Make marker <id>: <tip>")
//   native-header-resize <id> <logical column> <delta points> drag the actual native header divider
//   expect-native-header-resize-retained <id> <logical column> compare the last dragged width
//   expect-native-split-retained <divider id> compare its live position after a real pointer drag
//   expect-native-columns <id> [fit|scroll|any] the native columns keep
//                           the shared header's sizes, hidden sections and
//                           stretching; content-sized headers fit their
//                           actual native title bounds; fit: no sideways scrolling (6 s)
//   native-dialog-size <w> <h> set the focused native dialog's content size
//   native-drag <row-id> <row-id> drag a native outline row onto another
//                           through the outline's own drag source and drop
//                           target, logging moved|refused|not draggable
//   expect-native-focus <id> [<regex>] the keyboard is in that native control
//                           (6 s); with a regex, in a text editor there whose
//                           text matches (a row being named)
//   expect-native-selection <outline-id> <row-id|-|*> the native outline's
//                           selected row, in sight, is its presenter's (6 s);
//                           - none, * whichever the presenter selected;
//                           <table-id> <count> checks both actual row counts,
//                           and for a plain list (formula completions) that
//                           the native selected row is the presenter's
//   expect-native-layout    full-window canvas, floating card geometry and
//                           real AppKit hit testing above/around the canvas
//   expect-native-history [uid...] compare horizontal native history icons,
//                           marker geometry and rollback appearance with the
//                           actual model; optional IDs check native and shared
//                           selection (a single '-' checks empty selection);
//                           a folded timeline group's features are hidden,
//                           its folder cell in their place (mitcad#1077)
//   expect-native-tooltip <id> <regex> the tooltip AppKit shows for a native
//                           control, also one its owner supplies when shown
//                           (the timeline's cells, mitcad#1076) (6 s)
//   native-history-drag begin|to <index>|end send actual marker mouse events;
//                           separate steps let the real model settle during
//                           a single drag before its undo steps are merged
//   native-history-drag-now begin|to <index>|end send the same actual event
//                           immediately, including while the model is busy
//   expect-model-busy true|false assert the worker's actual state immediately
//   hold-model-preview true|false hold asynchronous previews before model
//                           work until released or cancelled by real UI input
//   hold-model-display true|false hold asynchronous display meshing (a
//                           preview's refinement) until released, also
//                           through a cancel: another job a panel's next
//                           preview waits for (mitcad#2118)
//   hold-model-job true|false start a job of the test's own ("test hold")
//                           that holds the model until released (false):
//                           a menu entry, a key or a queued call then
//                           meets a busy model, with nothing to give way
//                           (mitcad#2500)
//                           deaf: held through a cancel too
//   fail-model-step start|rolled-back|panel|panel-busy|end|idle the next such
//                           step throws as a read of the busy model does:
//                           an edit's inputs loaded, the same once the
//                           timeline is rolled back, a panel being built
//                           (panel-busy: hold-model-job deaf begins there),
//                           a command's view given back, a call that
//                           waits for the idle point (mitcad#8175)
//   hold-model-query true|false hold the reads off the UI thread (the
//                           sketch's body geometry, DocumentSession::
//                           queryAsync) before the model's work until
//                           released, also through a cancel: a read that
//                           gives way slowly (mitcad#3826)
//   hold-model-read true|false hold the reads that are waited for with the
//                           window running (the body edges in the sketch
//                           plane, DocumentSession::runReadJob) before the
//                           model's work until released or cancelled: a
//                           read that takes long, for as long as the
//                           test's steps need it (mitcad#7849)
//   kernel-hang <seconds>   from now on the geometry kernel's calls that
//                           may not return (core/ffi-kernel/src/kernel/abandon.rs)
//                           first wait that long, deaf to any cancel, as
//                           MITCAD_TEST_KERNEL_HANG; 0 for none (mitcad#4673)
//   queue-cloud-action-refresh queue the real Cloud signals during a held
//                           job, leaving a stale Revolve action to check
//                           after the job.
//   expect-native-history-wheel  mouse/trackpad history scrolling reaches
//                           both endpoints without leaving the history strip
//   test-manipulator-feedback check actual subpixel length/angle overlay
//                           events at two zooms, placements and cancellation,
//                           and a press on an arrow under a parameter label
//   menu-now <menu path> invoke the actual menu action without waiting for
//                           an active worker, to test document transitions
//   cancel-model-job <command name> cancel its running preview through the
//                           worker control, to test its interrupted result;
//                           normal interactive previews have no modal dialog
//   capture-undo-depth <var> read the real document's undo depth
//   expect-undo-depth <base> <change> assert its change since capture
//   expect-model-bodies <count> <volume-mm3> query real OCCT body volumes
//   expect-shown-body <uid> <occurrence|-> <volume-mm3>
//                           [min-x min-y min-z max-x max-y max-z] compare
//                           the viewer's actual clipped shape and world bounds
//   capture-shown-body <prefix> <uid> <occurrence|-> save that actual shape's
//                           volume and world bounds as prefix_volume,
//                           prefix_min_x/y/z and prefix_max_x/y/z variables
//   expect-shown-body-meshes <uid> <occurrence|-> <faces> wait until the
//                           shape the view draws for the body has that many
//                           faces, each with a triangulation lying on it
//                           where the view places it (io::triangulation_on_face);
//                           logs "TestDriver: shown body <uid>[ in
//                           <occurrence>]: N of N faces meshed on their faces"
//   expect-shown-face <uid> <occurrence|-> <face name regex> yes|no  wait
//                           until the body as the view shows it, an open
//                           command's preview included, has (or has not) a
//                           face whose name matches (mitcad#6672: the end a
//                           thread's preview chamfers)
//   expect-body-edges-unmeshed <uid> wait until no edge of the shown body's
//                           own shape has a 3D polygon, which only the view's
//                           presentations meshing an edge by itself write
//                           (mitcad#1553); logs "TestDriver: body <uid>: 0 of
//                           N edges with a 3D polygon"
//   expect-view-own-shapes  wait until the view shows a sketch profile, a
//                           sketch entity and a datum plane, and none of the
//                           shapes they are drawn from (meshed by their
//                           presentations on the UI thread) has a face, edge
//                           or vertex of a shown body's shape (mitcad#1586);
//                           logs "TestDriver: view's own shapes: N profiles,
//                           N sketch entities and N datum planes shown, 0 of
//                           the bodies' N faces, edges and vertices shared"
//   expect-native-dialog-gone <regex> [seconds] assert native window closed
//                           These native steps require the macOS AppKit UI.
//                           key/type/button/menu/focus-dialog/screenshot
//                           also use AppKit when native controls have focus.
//
// Windows:
//   focus-dialog <title regex> [seconds]  wait for a visible window of the
//                           application with that title (a dialog); key,
//                           type and button then go to it. A message box has
//                           no title on macOS: the regex is matched with its
//                           text and informative text there (a script
//                           gives both: '^Restore Version$|^Restore v1 ').
//                           A window with its design's name in a row under
//                           its title bar (Parameters) also matches as
//                           "<title> — <design>": '^Parameters — Bracket$'
//                           is that design's of several open (mitcad#6873)
//   focus-main              give them to the main window again (a dialog
//                           that closed is replaced by the main window too)
//   reveal-widget <objectName> scroll a named, visible Qt widget into view
//                           without changing focus or activating the widget;
//                           subsequent input still uses its logged place
//   dialog-reveal-widget <objectName>  the same in the window focus-dialog
//                           chose (a dialog's form scrolled to its lower
//                           sections for a picture, mitcad#5577)
//   focus-widget <objectName> focus a visible Qt widget in the target window
//                           or active popup; it becomes screenshot-dialog's target
//   expect-focus-widget <objectName> wait until the widget with the keyboard
//                           has that name (mitcad#4641)
//   expect-text-selection <objectName> <text> <selected>  wait until a named
//                           line edit or text box of several lines (lines
//                           joined by \n) in the target window has exactly
//                           that text with exactly that part selected (''
//                           for none), with or without the keyboard
//                           (mitcad#4641)
//   expect-accent-highlight wait until the application's palette and the
//                           palettes of the menus, text fields and item
//                           views have the accent's Highlight,
//                           HighlightedText and Accent (themePalette's of
//                           their scheme), and a menu's highlighted row,
//                           drawn by the application's style with the
//                           menus' palette, is the accent's band, inset and
//                           rounded, not the palette's square highlight;
//                           logs "TestDriver: accent highlight …"
//                           (mitcad#5565; not on macOS)
//   expect-input-focus <objectName> wait until the object the system's
//                           input method talks to
//                           (QGuiApplication::focusObject(), the focused
//                           window's focus object) has that name, such as
//                           an open popup's field; logs "TestDriver: input
//                           focus: focus object …, focus window …"
//                           (mitcad#5556)
//   expect-choice-readable <objectName> <ratio> a visible drop-down's
//                           shown option as its window draws it: the text
//                           at least <ratio>:1 against the field's own
//                           background and in the theme's text color
//                           (the application palette's Text, ButtonText
//                           or WindowText for a drop-down, within
//                           antialiasing); logs "TestDriver: choice
//                           readable: …" (mitcad#5716)
//   expect-focus-ring <objectName> wait until a visible widget has the
//                           keyboard and its window draws a ring in the
//                           accent at the middle of each of its edges, at
//                           least 3:1 against what is behind it; logs
//                           "TestDriver: focus ring: …" (mitcad#6317)
//   wheel-widget <objectName> <notches>  turn the wheel over the center of
//                           a visible widget in the target window; a list
//                           scrolls at most a page for one such step
//   dialog-resize <w> <h>   resize the focused Qt dialog in logical pixels
//   expect-dialog-appearance light|dark inspect its actual palette and scale;
//                           MITCAD_UI_REQUIRE_RETINA=1 additionally requires 2x
//   expect-command-search <filter> <current-id|@N|*|-> [disabled|shortcuts|hint|no-hint]
//                           check real search rows, enabled selection and native
//                           shortcut text; @N the N-th row the arrow keys can
//                           select (@1 the first), * any selected, - none;
//                           optional flag requires disabled rows, the macOS
//                           Command glyph, the mode's hint row first or no hint
//   expect-command-search-order <filter> <id> <id>... the commands are rows
//                           of the real search that can run, in this order,
//                           other rows possibly between them
//   expect-command-icon <id> <icon> [<other-id>] the command's action and
//                           its ribbon buttons render as app/icons/<icon>.svg
//                           (menus and the command search take the action's
//                           icon); with <other-id>, that command's icon differs
//   click-parameter <name> <column> click the real visible Qt table cell (0..5)
//   expect-parameter-cell <name> <column> <regex> visible|hidden|refused|absent
//                           check its actual text, filter visibility and error
//   expect-parameter-rows <name> <column> <regex> <count>  the parameter's
//                           rows in the table, wherever shown (under each
//                           heading of a grouped view, mitcad#3435): that
//                           many, each one's cell matching; logs
//                           "TestDriver: parameter <name> rows: ..."
//   expect-dialog-fits [<w> <h>] the focused Qt dialog's frame within its
//                           screen's available area, at most w x h (on a
//                           screen smaller than w x h the size alone,
//                           mitcad#6349), its
//                           dialog buttons visible outside any scroll area
//                           and its scroll areas reaching their ends (a
//                           window that is not a dialog, the macOS Settings
//                           window, may have no dialog buttons)
//   fit-main-frame <w> <h> [least] resize the Qt main window into an
//                           available frame using its actual titlebar/border
//                           margins; `least` raises <h> to the window's own
//                           minimum where it cannot be that short
//   expect-main-frame <w> <h> [least] its real frame fits that
//                           process-local area
//   expect-window-place <x> <y> <w> <h> the Qt main window (its document
//                           frame) with its frame's top left at x, y from its
//                           screen's available area's top left (as
//                           window-move) and its own area w x h (as
//                           window-resize), within a pixel (mitcad#1710)
//   expect-window-on-screen the Qt main window's whole frame within the
//                           primary screen's available area (mitcad#1710)
//   expect-window-covers-screen [available] the Qt main window in full
//                           screen, its frame and its own area its screen's
//                           whole area within a pixel (mitcad#3392; on
//                           Windows the system's window and client
//                           rectangles against its monitor's,
//                           win::nativeWindowRects); `available`: maximized,
//                           its own area filling its screen's available area
//                           below the title bar (mitcad#3503; on Windows
//                           zoomed by the system, its client area filling
//                           the monitor's work area so and its invisible
//                           borders alike on the sides and the bottom); logs
//                           "TestDriver: window covers its screen: …"
//   expect-widget-whole <object-name> the one visible Qt widget of that name
//                           as high as its text needs (else its minimum
//                           height) and cut by none of its parents (in view
//                           in a scroll area); in its own scroll area (the
//                           area's widget), that area's view whole, at
//                           least a line high and scrolling to its end
//                           (mitcad#1590); logs "TestDriver: widget whole: …"
//   expect-texts-whole [<object-name>] every visible text of the focused Qt
//                           dialog (else the main window), or of its visible
//                           widgets of that name (commandPanel; a check box
//                           itself, mitcad#7396), shown whole:
//                           labels, push buttons, check boxes, radio buttons
//                           and closed drop-downs' chosen entries as wide as
//                           their text needs (a wrapped label as high), a
//                           pixel's slack; tool buttons, editable fields,
//                           middle-eliding drop-downs, Ignored-width widgets
//                           and item views' cells are left out; names each
//                           cut text (mitcad#2851); logs "TestDriver: texts
//                           whole: …"
//   expect-mnemonics-unique each shortcut letter (mnemonic, Alt+<letter>)
//                           of the focused Qt dialog (else the main window)
//                           on one of its visible labels with a buddy and
//                           buttons only (a dialog button box's left out);
//                           names the texts that share one (mitcad#3068);
//                           logs "TestDriver: mnemonics unique: …"
//   expect-ampersands-hidden no visible plain-text label of the focused Qt
//                           dialog (else the main window) shows its
//                           shortcut marker as text: a label with a
//                           mnemonic has a buddy (mitcad#4886: a form row
//                           whose field is a layout gets none); names the
//                           labels that show it; logs "TestDriver:
//                           ampersands hidden: …" (vacuous on macOS, where
//                           Qt reads no mnemonics)
//   native-card-width <card> <w> drag a native side card's width handle
//                           (native.projectsCard, native.sidebar or
//                           native.inspectorCard) with AppKit mouse events
//                           towards w points
//   expect-native-card-width <card> <min> [max] its actual width, its
//                           content following it and the free canvas
//   expect-native-name-fits <regex> true|false a visible native text is
//                           shown whole (true) or elided (false)
//   native-screen-limit <w> <h> native secondary windows fit a w x h visible
//                           screen frame (0 0: the real one), as after a
//                           display change
//   expect-native-window-fits <title regex> that native window within its
//                           visible frame, its buttons visible and its whole
//                           body reachable by scrolling
//
// The log (lines are numbered; `mark` remembers where the log is):
//   mark
//   wait-log <regex> [seconds]     a line since the mark matches (30 s)
//   expect-log <regex> [seconds]   the same, 6 s by default
//                           (on a failure of these two, or of expect-ever,
//                           the message quotes the last line searched that
//                           begins as the regex does, up to its first ": "
//                           or its first special character: the state the
//                           app logged instead)
//   expect-no-log <regex>          no line since the mark matches (now)
//   expect-no-log-now <regex>      the same without waiting for the model
//                           first: while a hold (hold-model-preview and
//                           the like) keeps it computing (mitcad#5989; the
//                           other waits up to 60 s for the hold's end)
//   expect-ever <regex> [seconds]  a line anywhere in the log matches (also
//                           what was logged before the script started)
//   expect-never <regex>           no line in the whole log matches
//   capture <var> <regex> [seconds]   the last line since the mark that
//                           matches (10 s); group 1 (or all) into ${var}
//   set <var> <value>
//   tab-focus-value <var> <all-controls> <text-only>
//                           store the value for the current Qt tab focus setting
//   expect-near <actual> <expected> [rel] [abs]   numbers: |a - e| <=
//                           max(rel * |e|, abs); rel 1e-6, abs 0.01 by default
//   expect-less <smaller> <larger>   numbers: smaller < larger
//
// The system:
//   wait-idle [seconds]            no job computes (60 s)
//   background-job <label>  jobs of that label ("Computing <label>
//                           started" to "... done in", from this step on)
//                           count as nothing computing: wait-idle and the
//                           steps that give input go on beside them, as the
//                           user does (an installation in the background,
//                           mitcad#6292)
//   sleep <ms>
//   rest <ms>               as sleep, with the driver's own timer stopped
//                           for the time: MitCad at rest without the
//                           driver's ticks (mitcad#5745)
//   log-process-time <name>   logs "TestDriver: process time <name>: <p> ms
//                           in <w> ms, main thread <m> ms", the processor
//                           time of the process and of Qt's main thread
//                           since the last such step (the first: since the
//                           start), kept as ${name}, ${name}main and
//                           ${name}wall (mitcad#5745)
//   freeze-ui <ms> [loader-lock]   the UI thread blocked for the time, its
//                           event loop not run: a hang for the hang marker
//                           (HangWatchdog.hpp, MITCAD_HANG_WATCHDOG_MS;
//                           mitcad#1896), noted as its last action; with
//                           loader-lock it holds Windows' loader lock
//                           meanwhile (mitcad#6553)
//   command-memory-limit <MiB>   the memory guard of model commands with a
//                           limit of its own (1: every guarded command
//                           refused before it runs, as with no memory
//                           left; 0: the process's limits only, as at
//                           start; mitcad#4335)
//   expect-session-log <regex> [seconds]  a line of this run's session log
//                           file matches (SessionLog.hpp; 6 s)
//   look-picture <name> [dialog|popup|<widget>]  a picture for a look review
//                           (mitcad#5347): <name>.png in MITCAD_TEST_LOOK_DIR
//                           of the main window, the window the steps go to,
//                           the open popup or the main window cut to a
//                           widget; nothing without that folder
//   save-view-picture <png>   the view's picture as an assistant or a
//                           thumbnail gets it: its frame without the frame
//                           rate line (OcctViewer::grabPicture, mitcad#7962)
//   color-scheme light|dark   ask the platform for that colour scheme, as
//                           when the desktop's setting changes while Mitcad
//                           runs (MITCAD_TEST_COLOR_SCHEME at a step of the
//                           script's, mitcad#1104; Diagnostics.hpp)
//   view-repaint-now        ask Qt to repaint the viewport even during a job;
//                           MITCAD_LOG_TIMING=1 logs a presented frame
//   window-repaint          once the paint watch's earlier round has ended,
//                           the main window asks for a frame of its own
//                           (QWindow::requestUpdate), which Qt answers with
//                           a repaint of the whole window, as the title
//                           bar's buttons ask on hover on native Wayland: a
//                           round "Paint check after a repaint of the whole
//                           window" follows (PaintWatch.hpp; mitcad#4388)
//   start-page-opaque on|off   the Start page declared opaque
//                           (Qt::WA_OpaquePaintEvent) or not: `on` is the
//                           mistake mitcad#4349 fixed, for a test's check
//                           that its paint watch catches it
//   watch-start-page-order  from here on, whether one of the view's children
//                           that are under the Start page now (the cube's
//                           Home, Pan and Zoom buttons, its arrows and
//                           handle, the version) shows above it at a turn
//                           of the event loop, so in a frame (mitcad#6376)
//   expect-start-page-on-top   none did since then, and the cube's controls
//                           were placed at least once; ends the watch
//   watch-drawing-order     the same watch of the open drawing (mitcad#6380);
//                           the version watermark has to show above it then
//   expect-drawing-on-top   none of the controls was above the drawing since
//                           then, the watermark never under it, and the
//                           cube's controls were placed; ends the watch
//   application-font <percent>   the application font set to <percent>
//                           (50 to 300) of the run's font at its first such
//                           step, as when the system's font changes while
//                           MitCad runs (mitcad#5570)
//   screen-room <w> <h>|off   the available area, in logical pixels, that
//                           windows fitted to the screen take as the
//                           screen's from now on (framework/FitToScreen.hpp),
//                           and expect-dialog-fits with them: a low or a tall
//                           screen in one run (mitcad#7822); off: the real one
//   expect-file <path> [seconds]   the file or folder exists
//   expect-files <dir> <glob> <count> [seconds]   <count> files in <dir>
//                           match the glob (hidden ones included)
//   replace-file <path> <from>   the bytes of <from> written over <path> as
//                           another program's save does: a temporary file
//                           renamed over it (mitcad#5170)
//   expect-same-bytes <path> <other> yes|no [seconds]   the two files hold
//                           the same bytes, or not
//   expect-clipboard <regex> [seconds]   the clipboard's whole text matches
//                           (6 s); its line ends as put there (\r\n),
//                           (?m) for a line's ^ and $ (mitcad#1641)
//   expect-clipboard-file <path> [seconds]   the file holds exactly the
//                           clipboard's text, in UTF-8: a list's Save as
//                           Text… against its Copy as Text (mitcad#1641)
//   drop-files-logged <regex> <path>...  files dropped from the file
//                           manager onto the place the last line matching
//                           regex logs ("at x,y"): a drag enter, a move and
//                           a drop with the files' URLs, sent to the widget
//                           there that takes drops (mitcad#2204: onto a
//                           Projects panel row); fails when it refuses them
//   drop-files-on-widget <objectName> <path>...  the same at the middle of
//                           the main window's shown widget of that name
//                           (mitcad#2281: modelView, the 3D view)
//   screenshot <png>       the main window (the 3D view composed in, and an
//                           open popup menu drawn over it at its place, a
//                           submenu over the menus it was opened from,
//                           mitcad#5577)
//   screenshot-now <png>    the same at once, also while a job computes the
//                           model (mitcad#7292: a check under way)
//   screenshot-view <png>   the 3D view's framebuffer, as --screenshot
//   screenshot-screen <png> macOS: what the window server shows of the
//                           application's windows, the floating panels' child
//                           windows and their glass included (the others
//                           grab widgets; the 3D view of a session without a
//                           GPU may be blank in it)
//                           (headless tests: the visible Qt windows composed,
//                           without native chrome, glass or the 3D view)
//   screenshot-dialog <png> the window focus-dialog chose (the main window
//                           when none), as its widgets draw it
//   screenshot-widget <name> <png>  `screenshot` cut to the visible widget
//                           with that object name, such as timelineDock
//                           (the timeline, mitcad#961)
//   screenshot-popup <png>  the open popup (a drop-down's list, a menu) as
//                           its widgets draw it; fails with none open
//                           (mitcad#2851); a submenu with the menus it was
//                           opened from, each at its place in one picture,
//                           transparent between them (mitcad#5577). It and
//                           screenshot-dialog log what they grabbed and
//                           whether the window system has exposed that
//                           window ("TestDriver: screenshot-dialog of
//                           <class> '<title>', <w> x <h> at <x>,<y>,
//                           exposed yes|no, saved as <png>": the hidden
//                           display draws no title bars, so a look script
//                           names each picture's window from it)
//   screenshot-tooltip <png>  the tooltip on show (after tooltip-logged);
//                           its text logged as "Tooltip shown: <text>",
//                           which wait-log reads; fails with none on show
//   quit [code]           end at once, with exit code <code> (0)
//   kill                    end the process at once, as a killed app would
//                           (no cleanup, autosave files stay), exit code 0
//   stay                    at the end of the script: do not exit
//
// Native windows (mitcad#2152, TestDriverNativeWindows.cpp):
//   expect-design-native yes|no   whether the 3D view or one of its parents
//                           below the top-level window has a native window
//                           of its own (logged "Design native windows: …")
//   expect-screen-beside-cards <card>...   the screen as the system shows it
//                           (QScreen::grabWindow), 6 px right of each named
//                           Floating card, has the view's background, no
//                           dark frame; where the system draws no window
//                           (Windows' session 0) logged "Screen beside
//                           cards: not drawn here, not checked"
//   expect-screen-shows-view [<png>]   the screen as the system shows it
//                           (QScreen::grabWindow) shows the 3D view's own
//                           frame where no other widget covers the view:
//                           at most 3 % of a grid's points off by more than
//                           60, polled up to 6 s (mitcad#5171); <png> keeps
//                           the window as the screen shows it and the
//                           view's frame (<png>-frame.png); logged "Screen
//                           shows the view: …". For X11 displays
//
// Example (see tools/ui-scripts/ for the workflow tests):
//   command sketch.create
//   expect-log 'Create Sketch: select a plane'
//   click-logged 'Datum xy'
//   key r
//   sketch-click 0 0
//   type 40
//   key Tab
//   type 25
//   key Return
//   expect-log 'Added rectangle 40 x 25 mm'

#include <atomic>
#include <cstddef>
#include <deque>
#include <functional>
#include <iterator>
#include <memory>
#include <optional>
#include <utility>
#include <vector>

#include <QElapsedTimer>
#include <QEvent>
#include <QHash>
#include <QKeyCombination>
#include <QList>
#include <QMutex>
#include <QObject>
#include <QPoint>
#include <QPointer>
#include <QString>
#include <QStringList>

class QAction;
class QImage;
class QRegularExpression;
class QRegularExpressionMatch;
class QTimer;
class QWidget;

namespace mitcad {

class GlassCard;

class TestDriver : public QObject {
public:
  // Reads MITCAD_TEST_INPUT; without it nothing happens (no handler, no
  // timer). Create it once the QApplication exists and before the main
  // window, so that the log of the start-up is recorded; the driver finds the
  // window itself.
  TestDriver();
  ~TestDriver() override;
  TestDriver(const TestDriver&) = delete;
  TestDriver& operator=(const TestDriver&) = delete;

  bool active() const { return m_active; }
  // Whether the script ended (done or failed) and asked the application to
  // exit, with the status it asked for. An exit asked before the main event
  // loop runs (a step that failed while a start-up open still computed in
  // its own loop) does not reach that loop, which would then never end:
  // main() takes the status instead of starting it (mitcad#1933).
  bool left() const { return m_left; }
  int exitStatus() const { return m_exitStatus; }

  // A log line (from the message handler, any thread).
  void record(const QString& message);

  // How a step gives input: kIdle waits for the model, the others also for
  // the window to be free of modal dialogs (of the target window, or of the
  // main window).
  enum StepKind { kPlain = 0, kIdle = 1, kInputOfTarget = 2, kInputOfMain = 3 };
  struct StepSpec {
    const char* name;
    int minArgs;
    int maxArgs; // -1: any number
    int kind;
  };
  // The steps of an area file (mitcad#2173): their specs, and the chain that
  // runs them (nullptr for the files whose run function run() calls first).
  // TestDriver.cpp keeps the common steps (keys, clicks, menus, the log,
  // screenshots); the check's UI test selection gives a test that declares
  // TestDriver.cpp only the area files whose steps its scripts use.
  struct StepArea {
    const StepSpec* specs;
    std::size_t count;
    void (TestDriver::*run)(const QString& name, const QStringList& args, int line);
  };

private:
  struct Step {
    int line = 0;
    QString text; // the script line, for the log
    QString name;
    QStringList args; // as written; ${...} is expanded when it runs
  };
  struct KeyPress {
    int key = 0;
    Qt::KeyboardModifiers modifiers;
    QString text;
    // The platform's codes of the key's place (key-russian, mitcad#5001);
    // 0: none, as for the other steps.
    quint32 nativeScanCode = 0;
    quint32 nativeVirtualKey = 0;
  };

  void load(const QString& path);
  void tick();
  void run(const Step& step);
  void fail(int line, const QString& reason);
  bool verifyHeadlessCompletion();
  void finish();
  void leave(int code);
  // Slow steps (mitcad#5740): endStep ends the step being timed (logging it
  // when it took over 1 s, with its notes and `note` after its text);
  // noteStep adds a note to the step being timed (a limit it reached, once);
  // noteStart logs the application's start, once; both add the pick place
  // searches made since the last step's end (PickSearchNotes, mitcad#5766)
  // and the timed parts (StepTimings, mitcad#5772) after the text;
  // noteSent notes when a click step sent its click, after waiting for its
  // place (mitcad#5772); slowStep logs one;
  // writeStepFile writes the harness's file of the step in progress.
  void endStep(const QString& note = QString());
  void noteStep(const QString& note) const;
  void noteSent() const;
  void noteStart(const QString& what);
  void slowStep(const QString& place, double seconds, const QString& text);
  void writeStepFile(const QString& content) const;

  bool expand(const QString& raw, QString& out, QString& error) const;
  QWidget* inputWindow(const Step& step) const;
  QWidget* targetWindow() const;
  QWidget* topWindow() const;
  QWidget* viewer() const;
  bool findMain();
  static bool dialogMatches(const QWidget* window, const QRegularExpression& re);
  static bool isBlocked(const QWidget* window);
  bool computing() const;

  // Waiting: `ready` is polled every tick (without side effects), `then`
  // runs once it holds; `gate` (a window) must also not be blocked by a
  // modal dialog.
  void whenReady(std::function<bool()> ready, double seconds, const QString& timeoutMessage,
                 std::function<void()> then = {}, QWidget* gate = nullptr);
  void pollWait();

  // The log.
  int lineCount() const;
  int findLine(const QRegularExpression& re, int from, QString* line = nullptr) const;
  int findLastLine(const QRegularExpression& re, int from, QString* line = nullptr,
                   QRegularExpressionMatch* match = nullptr) const;
  // The last logged "<name> at x,y" that matches, never one that a later
  // "<name> out of sight" withdrew (mitcad#6351): false then, with the
  // reason in m_waitDetail. A Browser row scrolled away, or not shown yet,
  // is scrolled into sight (revealBrowserRow), so that a waiting step finds
  // its new place.
  bool loggedPoint(const QRegularExpression& re, int from, QPoint& out) const;
  // Scrolls the shown Browser to the first row out of its sight whose place
  // would match; false when there is none.
  bool revealBrowserRow(const QRegularExpression& re) const;
  bool sketchPoint(double x, double y, QPoint& out) const;
  // A click at `at` (window pixels) where the shown 3D view tooltip lies
  // (mitcad#4105, TestDriverSketch.cpp): the press sent where the platform
  // sends it (showViewToolTip's pressOverShownToolTip), logged as "press
  // under the tooltip at x,y goes to the view|tooltip (how)"; false after
  // fail() when it would go to another window. `pressedTip` is the tip
  // when it took the press. The release follows where the press went and
  // logs whether the tip closed.
  bool pressUnderTooltip(const QPoint& at, int line, QPointer<QWidget>& pressedTip, bool& tipTookPress);
  void releaseUnderTooltip(const QPoint& at, const QPointer<QWidget>& pressedTip, bool tipTookPress);
  // Whether the edited sketch's logged places may be read (mitcad#3510): none
  // pending (SketchController::viewPlacesPending: a navigation, a wheel's
  // zoom glide, still going) or `since` waited kSettleLimitMs for them.
  bool sketchPlacesSettled(const QElapsedTimer& since) const;
  bool drawingSheetPoint(double x, double y, QPoint& out) const;
  bool viewPoint(double xPercent, double yPercent, QPoint& out) const;
  bool fitBesideCards(const QString& why);

  // Events. Gestures and keys are queued, one event per tick.
  void queue(std::function<void()> action);
  void sendKey(const KeyPress& press);
  void sendKeyHalf(const KeyPress& press, bool down);
  // The widget a key goes to (the target window activated by Qt when the
  // system did not activate it); `window` gets the target window.
  QWidget* keyReceiver(QWidget*& window);
  // The shortcut of the key, as the platform's key handling runs it: an
  // action, a QShortcut or a button of a shown widget whose key it is (never
  // a hidden tab's, mitcad#6770), or (mitcad#2095) the next key of a sequence
  // started by the keys before it; a key that starts or continues a sequence
  // and ends none waits for the next one.
  bool triggerShortcut(QWidget* window, const KeyPress& press);
  GlassCard* cardAt(const QPoint& windowPos) const;
  // The window the pointer steps' places are in (pointer-window,
  // mitcad#5878): the one chosen while it is in sight, else topWindow().
  QWidget* pointerWindow() const;
  // The window that takes the pointer at a place in pointerWindow()'s
  // coordinates: with no pointer-window, a native glass card there or the
  // top window, as before; with one, a tool window of it over the place,
  // the window, else the top window's card or the top window there.
  QWidget* pointerWindowAt(const QPoint& windowPos) const;
  void sendText(const QString& text);
  void sendMouse(QEvent::Type type, const QPoint& windowPos, Qt::MouseButton button, Qt::MouseButtons buttons,
                 Qt::KeyboardModifiers modifiers);
  void queueClick(const QPoint& at, Qt::MouseButton button, Qt::KeyboardModifiers modifiers, int clicks);
  // As queueClick on the widget that the logged line names (found by
  // revealedPanelPlace at `at`), aimed at where it is right before the
  // move and the first press: the layout can move it after the step read
  // its place (0.81.0 on macOS).
  void queueClickFollowing(const QString& logged, const QPoint& at, Qt::MouseButton button,
                           Qt::KeyboardModifiers modifiers, int clicks);
  // As queueClick at a drawing sheet's point (mm), aimed at where the sheet
  // shows it right before the move and the press.
  void queueSheetClick(double x, double y, const QPoint& at, Qt::MouseButton button, Qt::KeyboardModifiers modifiers,
                       int clicks);
  void queueDialogClick(const QPoint& at, int clicks, Qt::KeyboardModifiers modifiers = Qt::NoModifier);
  // A left drag in the focused dialog from `from` to `to` (top window
  // coordinates), the press's widget getting every move and the release.
  void queueDialogDrag(const QPoint& from, const QPoint& to);
  void queueDrag(const QPoint& from, const QPoint& to, Qt::MouseButton button, Qt::KeyboardModifiers modifiers);
  // hold-pick (mitcad#1703), hold-logged and drawing-sheet-hold (mitcad#3175): the press held
  // at `at` until the view (or a drawing's sheet) logs its pick list after log line `since`, at
  // most `limitMs`, then let go there.
  void queueHoldRelease(const QPoint& at, int since, qint64 limitMs, std::shared_ptr<QElapsedTimer> held);
  void testManipulatorFeedback();
  void showDialogStyleFixture(const QString& kind);
  void testDialogControls(const QString& kind);
  void testMacToolButtons();
  void testSketchFinishLayout();
  void testRibbonLabels(const QStringList& labels);
  void testRibbonScroll(const QString& expected);
  void testDesignChrome();
  void testInterfaceSize(double ratio);
  // `panelPercent`: Command panel icon size (mitcad#7665), 0: none chosen.
  void testTextIconSize(int textPercent, int iconPercent, const QString& family, int panelPercent);
  // The shown command panel's icons at `panelPercent`; no panel passes
  // unless it is `required`.
  bool panelIconsFit(int panelPercent, bool required);
  // The accessibility tree of the window in front, walked as a client
  // reads it, logged (mitcad#2227); over `maxNodes` nodes or `maxMs` ms
  // fails (0: no limit); `detail` > 0 lists the subtrees of that many
  // nodes, the hidden ones' too.
  void testAccessibleTree(int line, int maxNodes, int maxMs, int detail);
  // Windows: `client` (mitcad-uia-walk) reads the window through UI
  // Automation in one bulk read; a failed read or one over `maxMs` fails.
  void testUiaWalk(int line, const QString& client, int maxMs);
  // macOS (mitcad#7362): the shown windows read through their native
  // accessibility elements, with those of the step before (the ones that
  // are gone too); and `client` (mitcad-ax-walk) reading them from its own
  // process until testAxClientEnd().
  void testNativeAccessibility(int line);
  void testAxClient(int line, const QString& client);
  void testAxClientEnd(int line);
  void testNavigationRuntime();
  void testNavigationRelease();
  void testNavigationGestureState();
  void testDragZoom();
  void testDeviceScroll();
  void testPointerMoveNavigation(const QString& mode); // "" or "sketch-tool" (mitcad#4771)
  void testMiddleRightNavigation(const QString& afterTap); // mitcad#3138
  void setViewNavigation(const QString& scheme);
  void testNavigationControls(const QString& mode);
  void testMouseGestures(); // mitcad#3225
  void testThreeFingerNavigation(); // mitcad#3398
  void testTouchpadThreeFingerNavigation(bool rawMacContacts = false); // mitcad#3622, mitcad#3624
  void testLeftRightNavigation(); // mitcad#3864
  void testCubeNavigateControls(); // mitcad#3794
  void testDefaultTouchpadPan(); // mitcad#3794
  void testAssistantSetup(const QString& mode);
  void agentMenuChoice(const QString& row, const QString& state);
  void testFormulaBuilder();
  void openFormulaField(const QString& name);
  void testCellEditorWhole();
  void testFormulaToken(const QString& text, const QString& kind);
  void sendWheel(const QPoint& windowPos, int notches, Qt::KeyboardModifiers modifiers);
  void sendWheelTo(QWidget* target, const QPoint& global, int notches, Qt::KeyboardModifiers modifiers);
  // The main window (or the 3D view only), cut to `crop` when given.
  bool saveScreenshot(const QString& path, bool viewOnly, QWidget* crop = nullptr);
  // screenshot-screen in a headless test: the visible Qt windows composed.
  bool saveHeadlessScreen(const QString& path) const;
  // The visible top-level Qt windows composed at their places (null when
  // none shows); `count`, when given, gets their number.
  QImage topLevelWindowsImage(int* count) const;
  // On a failing step (mitcad#5742): a picture of the screen at that
  // moment, MITCAD_TEST_FAILURE_PICTURE.fail-<line>.png, its place logged;
  // and the step's own pictures (m_failurePictures, mitcad#6037).
  void saveFailurePicture(int line) const;
  // The same picture when the harness asks for it (mitcad#5743): the file
  // MITCAD_TEST_FAILURE_PICTURE.request, holding the line to name it by.
  void takeRequestedPicture();
  // Card widths and windows within the screen (mitcad#818,
  // TestDriverWindowFit.cpp): runs the step if it is one of those.
  bool runWindowFitStep(const QString& name, const QStringList& a, int line);
  bool runDocumentFrameStep(const QString& name, const QStringList& args, int line);
  // The Docked layout's docks hidden and shown again (mitcad#1455,
  // TestDriverDocks.cpp): runs the step if it is one of those.
  bool runDockStep(const QString& name, const QStringList& args, int line);
  // The interface walked (mitcad#1473, TestDriverWalk.cpp): runs the step
  // if it is one of those.
  bool runWalkStep(const QString& name, const QStringList& args, int line);
  // The orbit's center (mitcad#1791, TestDriverOrbitCenter.cpp): runs the
  // step if it is one of those.
  bool runOrbitCenterStep(const QString& name, const QStringList& args, int line);
  // The design window's native windows and the screen beside the Floating
  // cards (mitcad#2152, TestDriverNativeWindows.cpp): runs the step if it
  // is one of those.
  bool runNativeWindowStep(const QString& name, const QStringList& args, int line);
  // The closing of one walked command or context menu, carried from look to
  // look (TestDriverWalk.cpp, mitcad#5989, mitcad#7042); times of m_clock,
  // -1 for none yet.
  struct WalkWait {
    int line = 0;           // the walk's step
    QString item;           // the command; empty for a row and the last look
    qint64 begun = 0;       // when the command was started
    qint64 until = -1;      // when the walk gives it up
    qint64 since = -1;      // the first look, or the first after a close
    bool closing = false;   // something was closed already
    int startLines = 0;     // the log's lines when it was started
    int seenLines = -1;     // the lines last seen,
    qint64 quietSince = -1; // and since when there were no more
    qint64 computed = -1;   // when the model last computed
    qint64 escaped = -1;    // when Esc was last pressed
  };
  void walkNext(const QList<QPointer<QAction>>& actions, qsizetype index, int line);
  void walkClose(WalkWait wait);

  // A step's spec, from TestDriver.cpp's table or an area's; the area of a
  // step that an area file runs (mitcad#2173).
  static const StepSpec* findSpec(const QString& name);
  static const StepArea* areaOf(const QString& name);
  // The area files (mitcad#2173), each with its steps and their chain.
  static const StepArea kDocumentWindowSteps; // TestDriverDocumentWindows.cpp
  void runDocumentWindowStep(const QString& name, const QStringList& args, int line);
  static const StepArea kModelSteps; // TestDriverModel.cpp
  void runModelStep(const QString& name, const QStringList& args, int line);
  static const StepArea kViewShapeSteps; // TestDriverViewShapes.cpp
  void runViewShapeStep(const QString& name, const QStringList& args, int line);
  static const StepArea kViewPixelSteps; // TestDriverViewPixels.cpp
  void runViewPixelStep(const QString& name, const QStringList& args, int line);
  static const StepArea kViewCameraSteps; // TestDriverViewCamera.cpp
  void runViewCameraStep(const QString& name, const QStringList& args, int line);
  static const StepArea kNativeControlSteps; // TestDriverNativeControls.cpp
  void runNativeControlStep(const QString& name, const QStringList& args, int line);
  static const StepArea kSketchSteps; // TestDriverSketch.cpp
  void runSketchStep(const QString& name, const QStringList& args, int line);
  static const StepArea kPointerSteps; // TestDriverPointer.cpp
  void runPointerStep(const QString& name, const QStringList& args, int line);
  static const StepArea kPickSteps; // TestDriverPicks.cpp
  void runPickStep(const QString& name, const QStringList& args, int line);
  static const StepArea kWidgetSteps; // TestDriverWidgets.cpp
  void runWidgetStep(const QString& name, const QStringList& args, int line);
  static const StepArea kCommandSteps; // TestDriverCommands.cpp
  void runCommandStep(const QString& name, const QStringList& args, int line);
  static const StepArea kEnvironmentSteps; // TestDriverEnvironment.cpp
  void runEnvironmentStep(const QString& name, const QStringList& args, int line);
  static const StepArea kFileSteps; // TestDriverFiles.cpp
  void runFileStep(const QString& name, const QStringList& args, int line);
  static const StepArea kNavigationSteps; // TestDriverNavigation.cpp
  void runNavigationStep(const QString& name, const QStringList& args, int line);
  static const StepArea kAssistantSteps; // TestDriverAssistant.cpp
  void runAssistantStep(const QString& name, const QStringList& args, int line);
  static const StepArea kFormulaSteps; // TestDriverFormula.cpp
  void runFormulaStep(const QString& name, const QStringList& args, int line);
  static const StepArea kManipulatorSteps; // TestDriverManipulators.cpp
  void runManipulatorStep(const QString& name, const QStringList& args, int line);
  static const StepArea kDialogSteps; // TestDriverDialogs.cpp
  void runDialogStep(const QString& name, const QStringList& args, int line);
  static const StepArea kMacControlSteps; // TestDriverMacControls.cpp
  void runMacControlStep(const QString& name, const QStringList& args, int line);
  static const StepArea kChromeSteps; // TestDriverChrome.cpp
  void runChromeStep(const QString& name, const QStringList& args, int line);
  // The steps of the files whose run function run() calls first.
  static const StepArea kWindowFitSteps;     // TestDriverWindowFit.cpp
  static const StepArea kDocumentFrameSteps; // TestDriverDocuments.cpp
  static const StepArea kDockSteps;          // TestDriverDocks.cpp
  static const StepArea kWalkSteps;          // TestDriverWalk.cpp
  static const StepArea kOrbitCenterSteps;   // TestDriverOrbitCenter.cpp
  static const StepArea kNativeWindowSteps;  // TestDriverNativeWindows.cpp
  static const StepArea kPointerFrameSteps;  // TestDriverPointerFrames.cpp
  void runPointerFrameStep(const QString& name, const QStringList& args, int line);

  bool m_active = false;
  QTimer* m_timer = nullptr;
  QElapsedTimer m_clock;
  qint64 m_notBefore = 0;
  int m_stepMs = 50;
  int m_settleMs = 250;
  bool m_stepTimes = false; // MITCAD_TEST_STEP_TIMES=1 (mitcad#5330)
  bool m_stepParts = false; // MITCAD_TEST_STEP_PARTS=1 (mitcad#6552)
  // The step being timed for the slow steps (mitcad#5740): m_clock's time at
  // its start (-1: none), its line and text; the script's file name.
  qint64 m_stepStartMs = -1;
  int m_stepLine = 0;
  QString m_stepText;
  mutable QString m_stepNote; // limits it reached (noteStep; a const wait's check adds one too)
  QString m_scriptName;
  bool m_startTimed = false; // the application's start noted at the first step
  // The harness's values of this start (MITCAD_TEST_LAUNCHED_MS,
  // MITCAD_TEST_LEFT_FILE, MITCAD_TEST_STEP_FILE), taken out of the
  // environment.
  qint64 m_launchedMs = 0;
  QString m_leftFile;
  QString m_stepFile;

  std::vector<Step> m_steps;
  std::size_t m_next = 0;
  int m_line = 0; // the script line being run
  QString m_error;
  int m_errorLine = 0;
  bool m_stay = false;
  bool m_finished = false;
  bool m_left = false;
  int m_exitStatus = 0;
  QMetaObject::Connection m_nativeJobClickConnection;
  QString m_nativeJobClickLabel;
  int m_nativeJobClickLine = 0;
  QMetaObject::Connection m_nativeJobHistoryDragConnection;
  QString m_nativeJobHistoryDragLabel;
  int m_nativeJobHistoryDragLine = 0;
  QMetaObject::Connection m_jobPickConnection;
  QString m_jobPickLabel;
  int m_jobPickLine = 0;
  QMetaObject::Connection m_jobInputConnection; // input-on-job (mitcad#6161)
  QString m_jobInputLabel;
  int m_jobInputLine = 0;

  QPointer<QWidget> m_main;
  QHash<QString, QPointer<QWidget>> m_documentWindows;
  QPointer<QWidget> m_dialog; // the target of key, type and button; else the main window
  QPointer<QWidget> m_grab;   // the widget a pressed mouse button belongs to
  std::optional<QPoint> m_pointerHeld; // pointer-logged's held press
  QPointer<QWidget> m_pointerTarget; // the last ungrabbed pointer receiver
  QPointer<QWidget> m_pointerWindow; // pointer-window's window; none: the top window (mitcad#5878)
  QPointer<QWidget> m_lastPressed;   // the widget the last mouse press went to (typed text's note)
  // The submenu a popup stage opened ("Sub/Item"), taken by the stage
  // that chooses in it; set only while that stage is queued.
  QPointer<QWidget> m_submenu;
  bool m_inSubmenu = false;
  QPointer<QObject> m_found;  // what a wait found
  QList<QPointer<QWidget>> m_walkKeep; // the windows a walk leaves open
  QString m_walkCommand;               // and the command it leaves open
  // How long each command of the walk took from its start until it was
  // closed, for the step's slow line (mitcad#7042).
  QList<std::pair<qint64, QString>> m_walkTimes;
  mutable QPointer<QWidget> m_viewer;

  std::deque<std::function<void()>> m_micro;
  // The kind (StepKind) of the step taken last, whose events m_micro holds:
  // a step's other than kPlain wait while a job's wait keeps the user's
  // input back (TestSync::InputHeld, mitcad#5991).
  int m_microKind = kPlain;
  // The keys of a key sequence pressed so far (G of G, L), waiting for the
  // rest of it (mitcad#2095), and the window they were pressed in. A
  // `type` step or a key in another window drops them (mitcad#2096).
  QList<QKeyCombination> m_sequenceKeys;
  QPointer<QWidget> m_sequenceWindow;
  void dropSequence(const QString& why);
  // The edited sketch's layouts counted at the last expect-sketch-layouts:
  // of the dimensions, of the symbols (mitcad#6625).
  std::pair<int, int> m_sketchLayoutsSeen{0, 0};
  bool m_waiting = false;
  std::function<bool()> m_ready;
  std::function<void()> m_then;
  QElapsedTimer m_waitClock;
  qint64 m_waitLimitMs = 0;
  QString m_waitMessage;
  mutable QString m_waitDetail; // a const check of a wait says why too (loggedPoint)
  // A waiting step's own pictures for its failure (mitcad#6037): set by its
  // check each time it is not ready, cleared when a wait starts or ends
  // ready; saveFailurePicture calls it with the failure picture's place
  // without its ending (MITCAD_TEST_FAILURE_PICTURE.fail-<line>).
  std::function<void(const QString&)> m_failurePictures;
  int m_waitLine = 0;
  QPointer<QWidget> m_gate;
  qint64 m_blockedSince = -1;
  qint64 m_busySince = -1;
  // When the harness's request for a picture was last looked for.
  qint64 m_pictureLookedMs = 0;

  QHash<QString, QString> m_vars;
  int m_mark = 0;

  mutable QMutex m_mutex;
  QStringList m_lines;
  QStringList m_backgroundJobs; // background-job's labels, under m_mutex
  std::atomic<int> m_started{0};
  std::atomic<int> m_ended{0};
  int m_ignoreStarted = -1;
};

} // namespace mitcad
