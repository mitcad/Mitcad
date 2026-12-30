# SPDX-License-Identifier: MIT
# check-all sources: app/tutorials app/webbrowser core/vcs/src/library tools/cli docs/examples/tutorials
# check-all sources: app/MainWindowStart.cpp app/WindowManager.cpp app/files/StartPage.cpp
# check-all sources: core/model-api/src/tutorial_bridge.rs
# check-all sources: app/framework/PaneMotion.cpp app/framework/FloatingLayout.cpp
"""In-app tutorials (mitcad#2012, docs/tutorials.md): a tutorials repository
of the test's own (a bare clone in a folder) as the only source; Help >
Tutorials... shows the Start page's tutorials (mitcad#2346), fetches the
source and shows its two-step tutorial's card, whose Start installs it and
opens it in the tutorial pane in the empty design under the page, through
the real CEF view of the web browser component the build made (the
tutorial's block made then, in its design). The page is under the strict
policy (mitcad#2401): its remote script tag and eval are refused. The
page's bridge (window.mitcad) starts the guide step; a step
naming a command MitCad does not have is refused; the step's callout,
dragged by its text, stays where it was put while a note shows, and a
double-click on it places it beside its target again (mitcad#3133); Escape with no command open
ends the step and the input is free, and the page shows it again; another
command is refused and logged, and the page hears of it; opening the intended command and
typing the intended value complete the steps and the page gets the events;
a page outside the tutorial's folder is not shown, and a link to the web
the user clicks is only offered to the system's browser after a question
naming its site (mitcad#2615); the callout's Leave Tutorial, clicked where
the callout was dragged to, ends the step and closes the pane, and the input
is free again.

The browser's sandbox (mitcad#2679): every run that starts the web browser
must log its sandbox's state ("Component browser: sandbox on (...)" or
"off (...)"; with MITCAD_TEST_EXPECT_SANDBOX=1 it must be on). The test's
own source is not MitCad's public repository, so the runs above allow its
tutorials without the sandbox (MITCAD_TEST_UNSANDBOXED_TUTORIALS=1, a test
run's allowance, logged); a run of its own without that allowance then
starts the same tutorial: where the first run logged the sandbox on, it
opens; where off, its source (listed by the settings, not trusted yet) is
asked about with the warning in words before the browser starts: Cancel
leaves it refused, and the next start's Trust and Open trusts the source
and opens the tutorial without the sandbox.

Then the example tutorials repository (docs/examples/tutorials, the seed of
the public tutorials repository, mitcad#2078) as the only source, in a run of
its own: its sketch-extrude tutorial's card is shown by Help > Tutorials...,
its Start installs and opens it, and each of its steps is done as a user
does it (Create Sketch on the XY plane, a rectangle, Finish Sketch, Extrude,
20 mm, OK) until the page hears that the last one is done, the design has
the block and the tutorial's progress is done. A UI change that breaks the
example fails here.

Then, in a third run of its own, a tutorial whose page reads the design
through the bridge's query (mitcad#2371): with no sketch open the open
sketch is refused; in an open sketch a 30 x 30 mm square held by its two
dimensions is free to move, and with its corner fixed fully constrained;
the last extrude of a cube with a circle sketched under it is a cut
through, a blind pocket or a new body (with the bodies and their volume);
a command, another design and a query not on the list are refused in
words.

With start-page (mitcad#2168, a test of its own): the example's tutorial
started while the Start page is shown, from its card that the page's own
Tutorials button shows (mitcad#2346), in the Floating and the Docked
layout, in three cases: the page at launch, the last design closed to the
page, and a modified design under the page. Each time the tutorial starts
in an empty design of its own (the page left for the empty design under
it, or New Design in a new window), its first step's Create Sketch button
is outlined, and the tutorial is done to its end. At launch and after the
last design closed, the window's Start page, shown again after the first
step, has the card In progress (step 1 of 5); over a modified design (the
tutorial's design another tab of the window) the user's design, shown again
at the end, keeps its block and its unsaved changes and its page's card
says Done.

With look (not a ctest): pictures of the Start page's tutorials, the
example's card not started and in progress, in both layouts, light and
dark, for a look; each run must log the scheme it asked for as in effect
(mitcad#2404: under Xvfb the platform may keep its light palette, and
MitCad then sets its own dark one).

With quit (mitcad#2394, a test of its own): MitCad quits with the example
tutorial's page open, started from the Start page's card at launch, its
first step started (in the Docked layout the Start page shown again over
it). CEF ends at the shutdown before the window and its tutorial pane go;
the run must end with exit code 0 and no fatal check of the browser
component. Every run of every mode fails on such a line in its log, and
on a helper process of the web browser that ended on a signal
(tools/ui_web_helpers.py, mitcad#6810).

With hold (mitcad#2368, a test of its own): a tutorial of the test's own
whose step with "hold" is done as the rectangle tool is picked in a sketch;
the page hears it once, the callout goes, clicks in the view with the tool
open add no geometry and a command is refused; the page's Continue starts
the next step, which releases the hold, and its rectangle is drawn; Finish
Sketch completes another step with hold, and Leave Tutorial during it frees
all input (a command and its pick in the view run again).

With placement (mitcad#2367, a test of its own): a tutorial of the test's
own whose page places its pane with window.mitcad.place, in the Floating
and the Docked layout and once more in the Floating layout with reduced
motion (MITCAD_REDUCED_MOTION=1): a place MitCad does not have is refused;
centred for its introduction (most of the window, the view held), at the
left, at the right with a step whose Browser row is clicked and picked
there (nothing held back), centred again for the review when the step is
done, then at the right for the next step. Each move animated (250 ms), or
at once with reduced motion; Leave Tutorial visible in every place; the
page never loaded again (its count of moves goes on); Leave Tutorial puts
the pane back at the left, hidden. In the animated Floating run the pane at
the right stands beside a drawing opened there (mitcad#7743): right of the
drawing's bar in a wide window, under the Drawings card in a narrow one,
over neither; Leave Tutorial takes it off the drawing.

With hints (mitcad#2366, a test of its own): a tutorial of the test's own,
in a run whose settings choose Alt + left to orbit: its page reads the
learner's keys and navigation gestures, the mouse's and the trackpad's each
on its own, and again after the scheme and a key changed while it runs
(mitcad#2439). On a Browser-row step the page plays its demonstration over
the row after its own delay; a click held back on the timeline reaches the
page and starts the hint at once; the page stops it, and the learner's own
click on the row through the playing hint completes the step. An orbit
step's demonstration shows the configured gesture until Leave Tutorial ends
it.

With resume (mitcad#2610, GitHub mitcad/Mitcad#758, a test of its own), in
one run: the example's tutorial left after its sketch, continued, and left
again during its Extrude (the panel then closed by the learner); each time
Help > Tutorials... shows its card in progress (step 3, step 4 of 5), its
Continue goes on in the design it was left in (no new design), the page
offers the step that design is ready for (Extrude, never the distance of a
closed panel), and the part is finished from there. After its end, the
page's Back to Tutorials leaves the tutorial and shows the list, where the
card says Done; Start Again starts it at its first step in a design of its
own, with no offer to continue. On Linux the run's many small files are in
the temporary folder, not in the output folder (local_files, mitcad#7525).

With old-windows (mitcad#2802, GitHub mitcad/Mitcad#867, a test of its own on
Windows): Windows' version as Chromium reads it given as Windows 8's
(MITCAD_TEST_WEB_WINDOWS_VERSION), where CEF's start would end MitCad with a
fatal check: over a design with a block and unsaved changes, the example
tutorial's Start and Component from Web are each refused in words before
the browser starts; the design keeps its block and its changes, takes a
second block, and MitCad quits with exit code 0.

With unread-windows (mitcad#3346, a test of its own on Windows): Windows'
version as Chromium reads it given as unread, where Chromium's own check of
the read would end MitCad: the tutorial's Start and Component from Web are
each refused before the browser starts, in words and log lines of their own
(not those of an old Windows), the files tried and where the run is in the
log, and the version read again at the second try; MitCad quits with exit
code 0.

With input-hint (mitcad#3841, follow-up of mitcad#3801, a test of its own):
a tutorial of the test's own whose page starts a step on Extrude's Operation
and plays its demonstration over it, in the Floating and the Docked layout,
each in a run of its own, in a low window with the panel's page scrolled to
its end (Operation above the page's view): the field is brought into view once as
the step starts and the demonstration plays on it; scrolled out of the
page's view by the learner, the demonstration waits (no frame drawn, not
ended) and the guide does not scroll it back; scrolled into view again, the
demonstration plays on the field.

With hold-commit (mitcad#3862, GitHub mitcad/Mitcad#1316, a test of its
own): a tutorial of the test's own whose one step asks for Extrude's
Distance 30 mm, Operation Cut and Extent All and targets the panel's OK
with holdCommit, in the Floating and the Docked layout, each in a run of
its own, in the tutorial's own design (a block and a smaller rectangle
sketched under it). OK held with an empty panel, then Esc: the hold is
cleared and the step stays. In a new panel the page reads Distance 30 mm
while Extent is Distance (state().panel), then Extent through_all and
Operation join; OK clicked while the preview computes and Enter are held
(commit_held with the panel's inputs), the design and the undo history
unchanged, and the page asks for Cut. The window resized: the outline on
OK follows it and the callout stays clear of it. With Cut the page
releases the hold, which alone makes nothing; the next OK makes one cut
with Extent All and completes the step.

With reopen (mitcad#5139, a test of its own): two tutorials of the test's
own; the first started and, at once, the second over it while the first
one's browser is made and its page loads; the second left with its page
shown; the first started again and left at once. Each closed page's
private request context is let go once, CEF ends at the quit with no
browser left open or being made, exit code 0, no fatal check.

With installed-scopes (mitcad#3504, follow-up of mitcad#3346, a test of its
own on Windows, app.ui-windows-tutorials-installed-scopes): this build's
installer installs MitCad silently just for the current user and for all
users, each in the installer's own folder, and the installed mitcad.exe is
started as the installer's last page starts it (in the installation's
folder) and as its Start menu shortcut starts it (the shortcut's target,
arguments and working folder). In each run, with the build's web browser
component: the example tutorial opens and is done, Back to Tutorials and
Start Again open it again, and Component from Web opens; no refusal, and
Windows' version read as Windows 10 or newer. Each run's version read and
where it ran (the log's run line: the program that started it, the
compatibility layers, the program, its working folder, elevation) are
printed, a failed run's too. Every run, and the installer just for the
current user, is started without administrator rights (Safer's normal user
level at medium integrity), as a person's start is by either route, also
where the tests' session is elevated; each started process must have it.
In each scope one more run, started as the installer's last page starts it,
has no web browser component yet: it is downloaded when the tutorial is
started (this build's component, signed with a key of the test's own, from a
local HTTPS server) and the tutorial opens right after the download.
Skipped (77) without an installer newer than mitcad.exe.

Usage: ui-tutorials-test.py <app> <cli> <output folder> [<Qt's bin> [<the built web browser component> [<example>]]]
       ui-tutorials-test.py resume <app> <cli> <output folder> [<Qt's bin> [<component> [<example>]]]
       ui-tutorials-test.py hold <app> <cli> <output folder> [<Qt's bin> [<component>]]
       ui-tutorials-test.py start-page <app> <cli> <output folder> [<Qt's bin> [<component> [<example>]]]
       ui-tutorials-test.py quit <app> <cli> <output folder> [<Qt's bin> [<component> [<example>]]]
       ui-tutorials-test.py old-windows <app> <cli> <output folder> [<Qt's bin> [<component> [<example>]]]
       ui-tutorials-test.py unread-windows <app> <cli> <output folder> [<Qt's bin> [<component> [<example>]]]
       ui-tutorials-test.py placement <app> <cli> <output folder> [<Qt's bin> [<component>]]
       ui-tutorials-test.py hints <app> <cli> <output folder> [<Qt's bin> [<component>]]
       ui-tutorials-test.py input-hint <app> <cli> <output folder> [<Qt's bin> [<component>]]
       ui-tutorials-test.py hold-commit <app> <cli> <output folder> [<Qt's bin> [<component>]]
       ui-tutorials-test.py reopen <app> <cli> <output folder> [<Qt's bin> [<component>]]
       ui-tutorials-test.py installed-scopes <app> <build folder> <output folder> <Mesa's bin> <component> [<example>]
       ui-tutorials-test.py look <app> <output folder> [<Qt's bin> [<component> [<example>]]]
       ui-tutorials-test.py prepare <output folder> [<example>]   (the sources and the steps, for the macOS wrapper)
       ui-tutorials-test.py prepare-start-page <output folder> [<example>]   (the same for the Start page's runs)
       ui-tutorials-test.py verify <output folder>
       ui-tutorials-test.py reading-themes <log>   (the theme the reading page logged, in the macOS wrapper's own run)
<example> is the example tutorials repository's folder; by default
docs/examples/tutorials of this checkout.
"""
import contextlib
import json
import os
from pathlib import Path
import re
import secrets
import shutil
import stat
import subprocess
import sys
import tempfile
import time
import zipfile

# No lock of Chromium's left in a run's browsing profile
# (tools/ui_web_profile.py, mitcad#2876).
import ui_web_profile
# No helper process of the web browser ended on a signal
# (tools/ui_web_helpers.py, mitcad#6810).
import ui_web_helpers
# Not the user's session logs (tools/ui_own_folders.py, mitcad#7812).
from ui_own_folders import own_folders

# The example tutorials repository (docs/tutorials.md).
EXAMPLE = Path(__file__).resolve().parent.parent / "docs" / "examples" / "tutorials"
# Its tutorial the second run drives, and the folder of that run.
EXAMPLE_TUTORIAL = "sketch-extrude"
EXAMPLE_RUN = "example"
# The tutorial whose page reads the design through the bridge's query
# (mitcad#2371), and the folder of its run.
READING_TUTORIAL = "reading"
READING_RUN = "reading"
# The longest one run of the application may take, in seconds; the ctests'
# TIMEOUTs (cmake/ui-tests/shared/ui-tutorials*.cmake) leave room for all their runs at
# this length (three runs, the Start page's six), so that a run that hangs is
# reported with its log rather than the whole test killed by CTest.
RUN_TIMEOUT = 300

STEPS = [
    {"id": "extrude", "text": "Open Extrude.", "target": {"command": "solid.extrude"},
     "done": {"started": "solid.extrude"}},
    {"id": "distance", "text": "Type 20 mm as the distance.", "target": {"input": "distance"},
     "done": {"input": "distance", "value": "20 mm"}},
    {"id": "finish", "text": "Click OK when the preview suits you.", "target": {"command": "solid.extrude"},
     "done": {"command": "solid.extrude"}},
]

# The page is shown under the tutorial pages' strict policy (mitcad#2401,
# docs/tutorials.md "The strict policy"): its remote script tag (an address
# nothing answers on, so only the policy's refusal tells) and eval are
# refused, and the page hears of it; its inline scripts run.
PAGE = """<!doctype html>
<html><head><meta charset="utf-8"><title>Two steps</title>
<script>
document.addEventListener('securitypolicyviolation', function (event) {
  console.log('mitcad:tutorial:policy blocked ' + event.effectiveDirective + ' ' + event.blockedURI);
});
</script>
<script src="http://127.0.0.1:9/remote.js"></script>
</head><body>
<h1>Two steps</h1>
<p>An extrude, step by step.</p>
<p><a href="%(outside)s">Outside page</a></p>
<p><a href="https://example.invalid/lesson">Web page</a></p>
<script>
function say(text) { console.log('mitcad:tutorial:' + text); }
try { eval('1 + 1'); say('eval ran'); } catch (error) { say('eval refused'); }
if (!window.mitcad) {
  say('no bridge');
} else {
  var steps = %(steps)s;
  var next = 0;
  function start(index) {
    mitcad.startStep(steps[index]).then(function () { say('started ' + steps[index].id); },
                                       function (error) { say('step refused: ' + error.message); });
  }
  mitcad.on('step_done', function (event) {
    say('done ' + event.step + ' ' + JSON.stringify(event.done));
    next += 1;
    if (next < steps.length) { start(next); }
  });
  mitcad.on('refused', function (event) { say('refused ' + event.command); });
  mitcad.on('step_left', function (event) {
    say('left ' + event.step + ' ' + event.reason);
    if (event.reason === 'escape') {
      // Escape stops the step shown; the page offers it again.
      var again = document.createElement('a');
      again.href = '#again';
      again.textContent = 'Show this step again';
      again.onclick = function () { again.remove(); start(next); return false; };
      document.body.appendChild(again);
    }
  });
  mitcad.state().then(function (state) { say('state mode=' + state.mode); });
  // A step naming a command MitCad does not have is refused with the reason.
  mitcad.startStep({text: 'Nothing', target: {command: 'no.such'}, done: {command: 'no.such'}})
    .then(function () { say('unknown command started'); },
          function (error) { say('unknown command refused: ' + error.message); start(0); });
}
</script>
</body></html>
"""

OUTSIDE = """<!doctype html>
<html><head><meta charset="utf-8"><title>Outside</title></head><body>
<p>A page outside the tutorial's folder.</p>
<script>
console.log('mitcad:tutorial:outside bridge=' + typeof window.mitcad + ' query=' + typeof window.mitcadQuery);
</script>
</body></html>
"""


# The reading tutorial's page (mitcad#2371): each link reads the design
# through window.mitcad and says what a lesson would conclude.
READING_PAGE = """<!doctype html>
<html><head><meta charset="utf-8"><title>Reading the design</title></head><body>
<h1>Reading the design</h1>
<p><a href="#square" onclick="checkSquare(); return false;">Check the square</a></p>
<p><a href="#cut" onclick="checkCut(); return false;">Check the cut</a></p>
<p><a href="#refusals" onclick="checkRefusals(); return false;">Check the refusals</a></p>
<p><a href="#theme" onclick="checkTheme('now'); return false;">Check the theme</a></p>
<script>
function say(text) { console.log('mitcad:tutorial:' + text); }
function near(a, b) { return Math.abs(a - b) < 1e-6; }
// The open sketch: a 30 x 30 mm square, free to move or fully constrained.
function checkSquare() {
  mitcad.query({query: 'sketch'}).then(function (sketch) {
    var thirty = sketch.dimensions.filter(function (d) { return !d.driven && near(d.value, 30); }).length;
    say('square lines=' + (sketch.curves.line || 0) + ' thirty=' + thirty + ' dof=' + sketch.dof + ' '
        + (sketch.fully_constrained ? 'fully constrained' : 'free to move') + ' open=' + sketch.open);
  }, function (error) { say('square refused: ' + error.message); });
}
// The last extrude: a cut through the cube, a blind pocket or a new body.
function checkCut() {
  Promise.all([mitcad.query({query: 'feature', type: 'extrude'}), mitcad.query({query: 'bodies'})])
    .then(function (answers) {
      var cut = answers[0], bodies = answers[1];
      var verdict = cut.operation !== 'cut' ? 'new body'
          : cut.extent.type === 'through_all' ? 'through' : 'blind pocket';
      var volume = bodies.bodies.reduce(function (sum, body) { return sum + body.volume; }, 0);
      say('cut ' + verdict + ': bodies=' + bodies.count + ' solids=' + bodies.solids
          + ' volume=' + Math.round(volume));
    }, function (error) { say('cut refused: ' + error.message); });
}
// A command, another design and a query not on the list: each refused.
function checkRefusals() {
  mitcad.call('query', {cmd: 'delete_feature', uid: 'F1'})
    .then(function () { say('write answered'); }, function (error) { say('write refused: ' + error.message); })
    .then(function () { return mitcad.query({query: 'bodies', design: 'Another design'}); })
    .then(function () { say('other design answered'); },
          function (error) { say('other design refused: ' + error.message); })
    .then(function () { return mitcad.query({query: 'timeline'}); })
    .then(function () { say('timeline answered'); }, function (error) { say('timeline refused: ' + error.message); });
}
// MitCad's theme (mitcad#3792): read on load, the page styled by it, and
// read again by a link after the Theme changed.
function checkTheme(when) {
  mitcad.state().then(function (state) {
    document.body.classList.toggle('dark', state.theme === 'dark');
    say('theme ' + when + ' ' + state.theme);
  }, function (error) { say('theme refused: ' + error.message); });
}
say('reading page ' + (window.mitcad && typeof window.mitcad.query === 'function' ? 'with query' : 'without query'));
checkTheme('on load');
</script>
</body></html>
"""


# The hints' tutorial (mitcad#2366): its page draws its own mouse and
# keycaps as SVG and plays them over the step's target with
# mitcad.demonstrate; the run's settings choose Alt + left to orbit
# (HINTS_SETTINGS).
HINTS_PAGE = r"""<!doctype html>
<html><head><meta charset="utf-8"><title>Hints</title></head><body>
<h1>Hints</h1>
<p><a href="#row" id="row">Start the Browser step</a></p>
<p><a href="#stop" id="stop">Stop the hint</a></p>
<p><a href="#show" id="show">Show the hint</a></p>
<p><a href="#controls" id="controls">Read the controls</a></p>
<script>
function say(text) { console.log('mitcad:tutorial:' + text); }
function svg(width, height, body) {
  return 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="' + width +
    '" height="' + height + '">' + body + '</svg>');
}
// The page's own mouse at x, with one button lit.
function mouseBody(x, lit) {
  var body = '<rect x="' + (x + 1) + '" y="1" width="30" height="44" rx="14" fill="#ffffff" stroke="#202020"' +
    ' stroke-width="2"/><line x1="' + (x + 16) + '" y1="1" x2="' + (x + 16) + '" y2="18" stroke="#202020"' +
    ' stroke-width="2"/><line x1="' + (x + 1) + '" y1="18" x2="' + (x + 31) + '" y2="18" stroke="#202020"' +
    ' stroke-width="2"/>';
  var lights = {left: [x + 3, 3, 12, 14], middle: [x + 13, 5, 6, 10], right: [x + 18, 3, 12, 14]};
  if (lit && lights[lit]) {
    var r = lights[lit];
    body += '<rect x="' + r[0] + '" y="' + r[1] + '" width="' + r[2] + '" height="' + r[3] +
      '" rx="3" fill="#2a9d5c"/>';
  }
  return body;
}
function mouse(lit) { return svg(32, 46, mouseBody(0, lit)); }
function capital(name) { return name.charAt(0).toUpperCase() + name.slice(1); }
// The keycaps of the keys held, then the mouse with its button lit.
function gesturePicture(gesture) {
  var x = 0;
  var body = '';
  gesture.modifiers.forEach(function (name) {
    var width = 16 + 9 * name.length;
    body += '<rect x="' + (x + 1) + '" y="9" width="' + width + '" height="26" rx="5" fill="#f0f0f0"' +
      ' stroke="#202020" stroke-width="2"/><text x="' + (x + 9) + '" y="27" font-family="sans-serif"' +
      ' font-size="14" fill="#202020">' + capital(name) + '</text>';
    x += width + 6;
  });
  return svg(x + 32, 46, body + mouseBody(x, gesture.input === 'scroll' ? 'middle' : gesture.input));
}
function gestureWords(gesture) {
  var how = gesture.input === 'scroll' ? 'scroll' : 'drag with the ' + gesture.input + ' button';
  return gesture.modifiers.length ? 'Hold ' + gesture.modifiers.map(capital).join(' + ') + ' and ' + how
                                  : capital(how);
}
function gestureText(gesture) {
  return gesture.input + (gesture.modifiers.length ? '+' + gesture.modifiers.join('+') : '');
}
// One device's gestures for an action (mitcad#2439), or "none".
function deviceText(navigation, device, action) {
  return navigation[device][action].map(gestureText).join(' ') || 'none';
}
// The learner's controls as they are now (mitcad#2439): View Front's key,
// the mouse's orbit and the trackpad's orbit, pan and zoom.
function readControls() {
  mitcad.shortcut('view.front').then(function (answer) {
    say('controls key ' + (answer.shortcuts.map(function (shortcut) { return shortcut.text; }).join(' ') || 'none'));
  });
  mitcad.navigation().then(function (navigation) {
    say('controls ' + navigation.platform + ': mouse orbit ' + deviceText(navigation, 'mouse', 'orbit') +
        ', mouse zoom ' + deviceText(navigation, 'mouse', 'zoom') +
        ', trackpad orbit ' + deviceText(navigation, 'trackpad', 'orbit') +
        ', trackpad pan ' + deviceText(navigation, 'trackpad', 'pan') +
        ', trackpad zoom ' + deviceText(navigation, 'trackpad', 'zoom'));
  });
}
// The row's hint: the mouse comes from below right, clicks with its left
// button there and lets go.
function rowHint(repeat) {
  return {label: 'Click Body1 with the left button', repeat: repeat, pause: 400, frames: [
    {image: mouse(''), offset: [70, 50], ms: 500},
    {image: mouse(''), move: true, ms: 700},
    {image: mouse('left'), ms: 500},
    {image: mouse(''), ms: 400}]};
}
function demonstrate(hint) {
  return mitcad.demonstrate(hint).then(function () { say('demonstrating'); },
                                       function (error) { say('demonstration refused: ' + error.message); });
}
var steps = {
  row: {id: 'row', text: 'Click Body1 in the Browser.', target: {browser: 'Body1'}, done: {pick: 'body'}},
  orbit: {id: 'orbit', text: 'Turn the view as the picture shows.', target: {view: true},
          done: {command: 'view.home'}}
};
if (!window.mitcad) {
  say('no bridge');
} else {
  mitcad.on('held', function (event) {
    say('held ' + event.place + ' ' + event.input + ' ' + (event.button || ''));
    // Held back: the hint at once, until the page stops it.
    if (event.step === 'row') { demonstrate(rowHint(0)); }
  });
  mitcad.on('demonstration_ended', function (event) {
    say('demonstration ended ' + event.step + ' ' + event.reason);
  });
  mitcad.on('step_done', function (event) {
    say('done ' + event.step + ' ' + JSON.stringify(event.done));
    if (event.step !== 'row') { return; }
    mitcad.startStep(steps.orbit).then(function () { return mitcad.navigation(); }).then(function (navigation) {
      var gesture = navigation.orbit[0];
      say('orbit gesture ' + gestureText(gesture));
      var picture = gesturePicture(gesture);
      return demonstrate({label: gestureWords(gesture), repeat: 0, frames: [
        {image: picture, at: [0.4, 0.5], anchor: [0.5, 0.5], ms: 300},
        {image: picture, at: [0.6, 0.5], anchor: [0.5, 0.5], move: true, ms: 800},
        {image: picture, at: [0.4, 0.5], anchor: [0.5, 0.5], move: true, ms: 800}]});
    });
  });
  document.getElementById('row').onclick = function () {
    mitcad.startStep(steps.row).then(function () {
      say('started row');
      // The page's own delay, then the hint once.
      setTimeout(function () { demonstrate(rowHint(1)); }, 300);
    });
    return false;
  };
  document.getElementById('stop').onclick = function () {
    mitcad.stopDemonstration().then(function (answer) { say('stopped ' + answer.stopped); });
    return false;
  };
  document.getElementById('show').onclick = function () { demonstrate(rowHint(0)); return false; };
  document.getElementById('controls').onclick = function () { readControls(); return false; };
  // The learner's keys and gestures; a demonstration with no step shown is
  // refused.
  mitcad.shortcut('view.front').then(function (answer) {
    say('shortcut view.front ' + answer.shortcuts.map(function (shortcut) { return shortcut.text; }).join(' '));
  });
  mitcad.shortcut('no.such').then(function () { say('shortcut of no.such'); },
                                  function (error) { say('shortcut refused: ' + error.message); });
  mitcad.navigation().then(function (navigation) { say('navigation orbit ' + gestureText(navigation.orbit[0])); });
  readControls();
  demonstrate(rowHint(1));
}
</script>
</body></html>
"""

# The hints' run's settings: Alt + left orbits (not the default scheme, and
# with a key held).
HINTS_SETTINGS = "[view]\nnavigationScheme=alt-buttons\n"


def git(folder, *args):
    subprocess.run(["git", "-c", "user.name=MitCad tests", "-c", "user.email=tests@example.invalid",
                    "-c", "core.autocrlf=false", *args], cwd=folder, check=True, stdout=subprocess.DEVNULL,
                   stderr=subprocess.STDOUT, timeout=60)


def remove(path):
    """A folder or file of an earlier run gone, git's read-only object files
    (Windows) too; an error if it cannot be removed."""
    path = Path(path)
    if path.is_dir() and not path.is_symlink():
        def writable(function, name, *_):
            os.chmod(name, stat.S_IWRITE)
            function(name)
        if sys.version_info >= (3, 12):
            shutil.rmtree(path, onexc=writable)
        else:
            shutil.rmtree(path, onerror=writable)
    elif path.exists() or path.is_symlink():
        os.chmod(path, stat.S_IWRITE)
        path.unlink()


@contextlib.contextmanager
def local_files(directory, name):
    """The folder of a run's many small files (the source's git
    repositories, the browser's profile, the settings, the cache and the
    installed tutorials: over 600 files). On Linux one in the temporary
    folder, gone after the run: a node of the test cluster reaches the build
    tree over the network, where making and removing them took seconds
    whenever the network was busy (mitcad#7525, mitcad#7870). Elsewhere
    `directory`, on the machine's own disk (and see settings_folder for
    Windows' temporary folders). The logs and the driver's steps stay in
    `directory` (beside_log)."""
    if sys.platform != "linux":
        yield directory
        return
    with tempfile.TemporaryDirectory(prefix="mitcad-tutorials-%s-" % name, ignore_cleanup_errors=True) as temporary:
        yield Path(temporary).resolve()


def beside_log(script, directory):
    """The driver's steps `script` in `directory` too, where the run's log
    goes: a failed step names its line."""
    kept = directory / script.name
    if script != kept:
        shutil.copyfile(script, kept)


def prepare(directory, example=None):
    """The tutorials repository (a bare clone, the source), the page outside
    it, and the test driver's steps (tutorials.mitcad-ui), after what an
    earlier run left is removed; and the example's run in a folder of its
    own (prepare_example)."""
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    for name in ("course", "source.git", "cache", "installed", "outside", "profile", "components",
                 "tutorials.mitcad-ui", "tutorials.log", EXAMPLE_RUN, READING_RUN):
        remove(directory / name)
    for left in directory.glob("settings-*"):
        remove(left)
    course = directory / "course"
    tutorial = course / "tutorials" / "two-steps"
    tutorial.mkdir(parents=True)
    (course / "mitcad-tutorials.json").write_text(json.dumps(
        {"format": "mitcad-tutorials", "version": 1, "name": "Test tutorials"}), encoding="utf-8")
    (tutorial / "tutorial.json").write_text(json.dumps(
        {"id": "two-steps", "title": "Two steps", "language": "en", "version": "1.0", "min_mitcad": "0.1.0",
         "license": "CC0-1.0", "description": "An extrude, step by step.", "start": "index.html"}),
        encoding="utf-8")
    outside = directory / "outside" / "outside.html"
    outside.parent.mkdir(parents=True)
    outside.write_text(OUTSIDE, encoding="utf-8")
    (tutorial / "index.html").write_text(
        PAGE % {"outside": outside.as_uri(), "steps": json.dumps(STEPS)}, encoding="utf-8")
    git(course, "init", "-q")
    git(course, "add", "-A")
    git(course, "commit", "-q", "-m", "Two steps")
    source = directory / "source.git"
    git(directory, "clone", "-q", "--bare", str(course), str(source))
    (directory / "tutorials.mitcad-ui").write_text(workflow(source.as_posix()), encoding="utf-8")
    prepare_example(directory / EXAMPLE_RUN, example)
    prepare_reading(directory / READING_RUN)
    return directory


def prepare_reading(directory):
    """The reading tutorial (mitcad#2371) in a tutorials repository of its
    own (cloned bare, the run's only source) and the test driver's steps for
    it (reading.mitcad-ui), in a folder of its own."""
    directory.mkdir(parents=True)
    course = directory / "course"
    tutorial = course / "tutorials" / READING_TUTORIAL
    tutorial.mkdir(parents=True)
    (course / "mitcad-tutorials.json").write_text(json.dumps(
        {"format": "mitcad-tutorials", "version": 1, "name": "Reading tests"}), encoding="utf-8")
    (tutorial / "tutorial.json").write_text(json.dumps(
        {"id": READING_TUTORIAL, "title": "Reading the design", "language": "en", "version": "1.0",
         "min_mitcad": "0.1.0", "license": "CC0-1.0", "description": "A page that checks the design.",
         "start": "index.html"}), encoding="utf-8")
    (tutorial / "index.html").write_text(READING_PAGE, encoding="utf-8")
    git(course, "init", "-q")
    git(course, "add", "-A")
    git(course, "commit", "-q", "-m", "Reading the design")
    source = directory / "source.git"
    git(directory, "clone", "-q", "--bare", str(course), str(source))
    (directory / "reading.mitcad-ui").write_text(reading_workflow(source.as_posix()), encoding="utf-8")
    return directory


def reading_workflow(source):
    """The test driver's steps for the reading tutorial (mitcad#2371): its
    page reads MitCad's theme on load and after Theme is set to Dark, Light
    and System again in Preferences (mitcad#3792); the open sketch, a
    30 x 30 mm square, free to move and then
    fully constrained; then the last extrude of a cube with a circle sketched
    under it, a cut through, a blind pocket and a new body; and is refused a
    command, another design and a query not on the list."""
    def command(entry):
        return "model-command '%s'" % json.dumps(entry)

    def extrude(extent, operation):
        definition = {"type": "extrude", "profiles": [{"sketch": "${circle}", "region": "${hole}"}],
                      "extent": extent, "operation": operation}
        if operation == "cut":
            definition["participants"] = ["${cube}"]
        return definition

    def check(link, said):
        return [
            "wait-idle",
            "mark",
            "invoke-widget tutorialPage clickLink '%s'" % link,
            "expect-log '^Tutorial page says: %s$' 30" % said,
        ]

    lines = [
        "wait-idle",
        "set-setting tutorials/sources '%s'" % json.dumps([source]),
        "mark",
        "command help.tutorials",
        "expect-log '^Start page section: tutorials$' 20",
        "expect-log '^Library fetched: tutorials Reading tests \\(\\) from ' 60",
        "expect-log '^Tutorials: listed %s \\(Reading the design\\) from .*: not started$' 30" % READING_TUTORIAL,
        "wait-idle",
        "mark",
        "button '^Start$' tutorialStart_%s" % READING_TUTORIAL,
        "expect-log '^Tutorial: installed %s 1\\.0 \\(2 files\\) into ' 30" % READING_TUTORIAL,
        "expect-log '^Tutorial: opened Reading the design ' 30",
        "focus-main",
        "expect-log '^Tutorial page loaded: file:.*/%s/index\\.html \\(bridge: yes\\)$' 90" % READING_TUTORIAL,
        "expect-log '^Tutorial page says: reading page with query$' 30",
        # MitCad's theme on load (mitcad#3792): Theme System, the desktop's;
        # which one is checked against the log afterwards (reading_themes).
        "expect-log '^Tutorial page says: theme on load (light|dark)$' 30",
    ]
    # Theme changed in Preferences with the page open: a fresh state call
    # gives the theme the window shows, Dark and Light whatever the
    # desktop's is (one of them the opposite of it), then System again.
    preferences_title = "^(Preferences|Settings)$"
    preferences_done = "ctrl+w" if sys.platform == "darwin" else "Return"
    for choice in ("Dark", "Light", "System"):
        lines += [
            "wait-idle",
            "mark",
            "command tools.preferences.appearance",
            f"focus-dialog '{preferences_title}'",
            "qt-choice preferencesTheme '%s'" % choice,
            f"key {preferences_done}",
            f"expect-dialog-gone '{preferences_title}'",
            "focus-main",
            "expect-log '^Preferences: theme %s$' 10" % choice.lower(),
            ("expect-log '^Theme: system [(](light|dark)[)]$' 10" if choice == "System"
             else "expect-log '^Theme: %s [(]preference' 10" % choice.lower()),
            "wait-idle",
            "sleep 500",
        ]
        lines += check("Check the theme", "theme now %s" % ("(light|dark)" if choice == "System"
                                                              else choice.lower()))
    # No sketch open: the open sketch is refused in words.
    lines += check("Check the square", "square refused: No sketch is open; .*")
    # A sketch on the XY plane, open in sketch mode (the planes zoomed clear
    # of the command card, as the example's steps do), with a 30 x 30 mm
    # square: its first corner fixed, then freed, so that only its two
    # dimensions hold it.
    lines += [
        "wheel 50 25 -3",
        "wait-idle",
        "mark",
        "command sketch.create",
        "expect-log '^Create Sketch: select a plane' 20",
        "expect-log '^Datum xy at ' 20",
        "click-logged '^Datum xy at '",
        "expect-log '^Sketch started on xy' 20",
        "wait-idle",
        "capture-model-text sketch '{\"query\": \"timeline\"}' features.0.uid",
        command({"cmd": "sketch.add_rectangle", "sketch": "${sketch}", "corner": [0, 0], "width": 30, "height": 30}),
        "wait-idle",
        # The fixed first corner: the first line's start.
        "capture-model-text corner '{\"query\": \"sketch\", \"uid\": \"${sketch}\"}' entities.0.start",
        command({"cmd": "sketch.set_fixed", "sketch": "${sketch}", "entities": ["${corner}"], "fixed": False}),
    ]
    lines += check("Check the square", "square lines=4 thirty=2 dof=2 free to move open=true")
    lines += [command({"cmd": "sketch.set_fixed", "sketch": "${sketch}", "entities": ["${corner}"]})]
    lines += check("Check the square", "square lines=4 thirty=2 dof=0 fully constrained open=true")
    # The square extruded 30 mm into a cube, a 10 mm circle sketched in the
    # middle of its bottom face's plane, and an Extrude Cut through it.
    lines += [
        "mark",
        "command sketch.finish",
        "expect-log '^Sketch finished' 20",
        "wait-idle",
        "capture-model-text square '{\"query\": \"profiles\", \"sketch\": \"${sketch}\"}' 0.region",
        command({"cmd": "add_feature", "def": {"type": "extrude",
                                               "profiles": [{"sketch": "${sketch}", "region": "${square}"}],
                                               "extent": {"type": "distance", "distance": 30},
                                               "operation": "new_body"}}),
        "wait-idle",
        "capture-model-text cube '{\"query\": \"bodies\"}' 0.uid",
        command({"cmd": "sketch.create"}),
        "wait-idle",
        "capture-model-text circle '{\"query\": \"timeline\"}' features.2.uid",
        command({"cmd": "sketch.add_circle", "sketch": "${circle}", "center": [15, 15], "diameter": 10}),
        "wait-idle",
        "capture-model-text hole '{\"query\": \"profiles\", \"sketch\": \"${circle}\"}' 0.region",
        command({"cmd": "add_feature", "def": extrude({"type": "through_all"}, "cut")}),
        "wait-idle",
        "capture-model-text cut '{\"query\": \"timeline\"}' features.3.uid",
    ]
    # 27000 mm³ less a 10 mm hole 30 mm deep.
    lines += check("Check the cut", "cut through: bodies=1 solids=1 volume=24644")
    # A blind pocket 10 mm deep, then a new cylinder 40 mm tall beside the cube.
    lines += [command({"cmd": "edit_feature", "uid": "${cut}",
                       "def": extrude({"type": "distance", "distance": 10}, "cut")})]
    lines += check("Check the cut", "cut blind pocket: bodies=1 solids=1 volume=26215")
    lines += [command({"cmd": "edit_feature", "uid": "${cut}",
                       "def": extrude({"type": "distance", "distance": 40}, "new_body")})]
    lines += check("Check the cut", "cut new body: bodies=2 solids=2 volume=30142")
    # A command, another design and a query not on the list: refused in
    # words, and the design as it was.
    lines += [
        "wait-idle",
        "mark",
        "invoke-widget tutorialPage clickLink 'Check the refusals'",
        "expect-log '^Tutorial page says: write refused: A tutorial page only reads the design: it cannot run "
        "delete_feature; the user makes every change$' 30",
        "expect-log '^Tutorial page says: other design refused: A tutorial page reads only the design of its own "
        "window \\(untitled\\), not Another design$' 30",
        "expect-log '^Tutorial page says: timeline refused: A tutorial page cannot read the query timeline; it "
        "reads sketch, feature and bodies$' 30",
        "expect-no-log '^Tutorial page says: .* answered$'",
        "wait-idle",
        "capture-model-number bodies '{\"query\": \"document\"}' bodies",
        "expect-near ${bodies} 2",
        # Leave Tutorial closes the pane.
        "mark",
        "command help.leave_tutorial",
        "expect-log '^Tutorial: pane closed$' 20",
        "wait-idle",
        "quit",
    ]
    return "\n".join(lines) + "\n"


def prepare_example(directory, example=None):
    """The example tutorials repository as a source of its own (its files
    committed into a repository and cloned bare, as a contributor's clone
    is) and the test driver's steps for its tutorial (example.mitcad-ui).

    Only min_mitcad of the copy's tutorial.json is changed: a development
    build has the version of CMakeLists.txt, older than the release the
    example asks for."""
    example = Path(example).resolve() if example else EXAMPLE
    if not (example / "mitcad-tutorials.json").is_file():
        raise RuntimeError("no example tutorials repository in " + str(example))
    directory.mkdir(parents=True)
    course = directory / "course"
    shutil.copytree(example, course)
    manifest_path = course / "tutorials" / EXAMPLE_TUTORIAL / "tutorial.json"
    manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    manifest["min_mitcad"] = "0.1.0"
    manifest_path.write_text(json.dumps(manifest, indent=2) + "\n", encoding="utf-8")
    git(course, "init", "-q")
    git(course, "add", "-A")
    git(course, "commit", "-q", "-m", "The example tutorials")
    source = directory / "source.git"
    git(directory, "clone", "-q", "--bare", str(course), str(source))
    (directory / "example.mitcad-ui").write_text(example_workflow(source.as_posix(), manifest), encoding="utf-8")
    return directory


def workflow(source):
    """The in-process test driver's steps (MITCAD_TEST_INPUT)."""
    block = {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
                                           "corner": [0, 0], "length": 30, "width": 20, "height": 10,
                                           "operation": "new_body"}}
    lines = [
        "wait-idle",
        # The test's repository the only source.
        "set-setting tutorials/sources '%s'" % json.dumps([source]),
        # Help > Tutorials...: the Start page's tutorials (mitcad#2346), a
        # card for the test's tutorial; Start starts it in the empty design
        # under the page.
        "mark",
        "command help.tutorials",
        "expect-log '^Start page section: tutorials$' 20",
        "expect-log '^Start page shown$' 20",
        "expect-log '^Library fetched: tutorials Test tutorials \\(\\) from ' 60",
        "expect-log '^Tutorials: listed two-steps \\(Two steps\\) from .*: not started$' 30",
        "wait-idle",
        "mark",
        "button '^Start$' tutorialStart_two-steps",
        "expect-log '^Tutorials: chosen two-steps \\(start\\)$' 20",
        "expect-log '^Tutorial: installed two-steps 1\\.0 \\(2 files\\) into ' 30",
        "expect-log '^Tutorial: starts in the empty design under the Start page$' 30",
        "expect-log '^Tutorial: opened Two steps ' 30",
        "expect-log '^Start page hidden$' 10",
        "focus-main",
        # The page has the bridge: the application's state, a step of a
        # command MitCad does not have refused, the first step shown.
        "expect-log '^Tutorial page loaded: file:.*/two-steps/index\\.html \\(bridge: yes\\)$' 90",
        # The strict policy (mitcad#2401): the remote script and eval
        # refused, the inline scripts run.
        "expect-log '^Tutorial page says: policy blocked script-src-elem http://127\\.0\\.0\\.1:9' 30",
        "expect-log '^Tutorial page says: eval refused$' 30",
        "expect-log '^Tutorial page says: state mode=idle$' 30",
        "expect-log '^Tutorial page says: unknown command refused: MitCad has no command no\\.such$' 30",
        "expect-log '^Guide: step extrude started: target command solid\\.extrude, navigation free$' 30",
        "expect-log '^Tutorial page says: started extrude$' 30",
        "expect-widget-property guideCallout visible true",
        "expect-widget-property guideCalloutText text 'Open Extrude.'",
        # A block, in the tutorial's own design: Extrude is offered only in
        # a design with a body, a sketch or a profile.
        "model-command '%s'" % json.dumps(block),
        "wait-idle",
        "expect-model-bodies 1 6000",
        # The callout moved by hand (mitcad#3133): a drag on its text puts it
        # lower for the step, which goes on; a note (a command refused) keeps
        # that place; a double-click on it places it beside its target again.
        "sleep 500",
        "capture calloutAt '^Guide: step extrude callout at (-?[0-9]+,-?[0-9]+) '",
        "capture calloutY '^Guide: step extrude callout at -?[0-9]+,(-?[0-9]+) '",
        "mark",
        "drag-from '^Guide: step extrude callout text at ' 0 200",
        "expect-log '^Guide: step extrude callout moved by hand to -?[0-9]+,-?[0-9]+$' 20",
        "capture movedAt '^Guide: step extrude callout moved by hand to (-?[0-9]+,-?[0-9]+)$'",
        "capture movedY '^Guide: step extrude callout moved by hand to -?[0-9]+,(-?[0-9]+)$'",
        "expect-less ${calloutY} ${movedY}",
        "expect-widget-property guideCallout visible true",
        "expect-no-log '^Guide: step extrude (left|done)'",
        "mark",
        "command sketch.create",
        "expect-log '^Guide: command sketch\\.create refused during step extrude$' 20",
        "expect-widget-property guideCalloutNote visible true",
        "expect-log '^Guide: step extrude callout at ${movedAt} [0-9]+x[0-9]+$' 20",
        # The note gone (its size as before), the double-click.
        "sleep 3500",
        "expect-widget-property guideCalloutNote visible false",
        "mark",
        "dblclick-logged '^Guide: step extrude callout text at '",
        "expect-log '^Guide: step extrude callout placed beside its target again$' 20",
        "expect-log '^Guide: step extrude callout at ${calloutAt} [0-9]+x[0-9]+$' 20",
        "expect-no-log '^Guide: step extrude (left|done)'",
        # Escape with no command open ends the step; the input is free (a
        # command the step held back runs); the page shows the step again.
        "mark",
        "focus-main",
        "key Escape",
        "expect-log '^Guide: step extrude left \\(escape\\)$' 20",
        "expect-log '^Tutorial page says: left extrude escape$' 20",
        "expect-widget-property guideCallout visible false",
        "mark",
        "command solid.box",
        "expect-log '^Command Box started' 20",
        "expect-no-log '^Guide: command'",
        "key Escape",
        "expect-log '^Command Box cancelled' 20",
        "wait-idle",
        "mark",
        "invoke-widget tutorialPage clickLink 'Show this step again'",
        "expect-log '^Guide: step extrude started: target command solid\\.extrude, navigation free$' 30",
        "expect-log '^Tutorial page says: started extrude$' 30",
        "focus-main",
        # Another command: refused, logged and heard by the page.
        "mark",
        "command sketch.create",
        "expect-log '^Guide: command sketch\\.create refused during step extrude$' 20",
        "expect-log '^Tutorial page says: refused sketch\\.create$' 20",
        "expect-no-log '^Command Create Sketch started'",
        # The intended command: the step is done, the page gets it and shows
        # the next step.
        "mark",
        "command solid.extrude",
        "expect-log '^Command Extrude started' 20",
        "expect-log '^Guide: step extrude done: the panel of solid\\.extrude opened$' 20",
        "expect-log '^Tutorial page says: done extrude \\{\"started\":\"solid\\.extrude\"\\}$' 20",
        "expect-log '^Guide: step distance started: target input distance, navigation free$' 20",
        # The intended value.
        "mark",
        "type-in '^Panel Extrude input distance at ' '20 mm'",
        "expect-log '^Guide: step distance done: 20 mm typed into distance$' 20",
        "expect-log '^Tutorial page says: done distance \\{\"input\":\"distance\",\"value\":\"20 mm\"\\}$' 20",
        "expect-log '^Guide: step finish started: ' 20",
        # A page outside the tutorial's folder is not shown (mitcad#2615):
        # the page stays in its folder, with its bridge.
        "mark",
        "invoke-widget tutorialPage clickLink 'Outside page'",
        "expect-log '^Tutorial page: refused a page outside the tutorial.s folder: file:.*/outside/outside\\.html$' 60",
        "sleep 500",
        "expect-no-log '^Tutorial page loaded: file:.*/outside/'",
        "expect-no-log '^Tutorial page says: outside '",
        "expect-no-log '^Tutorial bridge: '",
        # A link to the web the user clicked: not followed in the pane, the
        # system's browser offered after a question naming the site; No
        # opens nothing.
        "mark",
        "invoke-widget tutorialPage clickLink 'Web page'",
        "expect-log '^Tutorial page: a link to the web, example\\.invalid$' 60",
        "expect-log '^Tutorial: asks to open a page of example\\.invalid in the web browser$' 20",
        # Match the question text too, since macOS message boxes have no title.
        "focus-dialog '^Tutorials$|^The tutorial links to a page on example\\.invalid, "
        "outside MitCad\\. Open it in your web browser\\?$' 20",
        "button '^No$'",
        "expect-log '^Tutorial: the page of example\\.invalid was not opened$' 20",
        "focus-main",
        "expect-no-log '^Tutorial page loaded: https:'",
        # The callout's Leave Tutorial, clicked where the callout was moved
        # to (mitcad#3133): the step ends, the pane closes, the input is
        # free.
        "mark",
        "drag-from '^Guide: step finish callout text at ' 0 150",
        "expect-log '^Guide: step finish callout moved by hand to ' 20",
        "sleep 200",
        "click-logged '^Guide: step finish leave button at '",
        "expect-log '^Guide: step finish left \\(leave\\)$' 20",
        "expect-log '^Tutorial: pane closed$' 20",
        "expect-widget-property guideCallout visible false",
        "key Escape",
        "expect-log '^Command Extrude cancelled' 20",
        "wait-idle",
        "mark",
        "command sketch.create",
        "sleep 500",
        "expect-no-log '^Guide: command'",
        "key Escape",
        "wait-idle",
        "expect-never '^Tutorial page says: (remote script ran|eval ran)$'",
        "quit",
    ]
    return "\n".join(lines) + "\n"


def example_workflow(source, manifest):
    """The test driver's steps for the example's tutorial in a new design:
    each step its page shows, done as the step's text asks."""
    lines = (["wait-idle"] + example_open(source, manifest) + example_first_step() + example_steps()
             + ["quit"])
    return "\n".join(lines) + "\n"


def example_listed(manifest, words):
    """The log's line of the example's card on the Start page with its
    progress (`words` a regular expression: TutorialProgress::words)."""
    return "'^Tutorials: listed %s \\(%s\\) from .*: %s$'" % (EXAMPLE_TUTORIAL, re_text(manifest["title"]), words)


def example_open(source, manifest, via="menu", download=False):
    """The example's tutorial shown as a card on the Start page (mitcad#2346)
    by Help > Tutorials... (`via` "menu") or by the page's own Tutorials
    button ("button", the page shown), started from its card, installed and
    opened: the driver's steps up to its page loaded with the bridge. With
    `download` no web browser component is installed yet: its download is
    asked for and accepted, and the tutorial opens right after it
    (mitcad#3504)."""
    title = manifest["title"]
    lines = [
        # The example's repository the only source.
        "set-setting tutorials/sources '%s'" % json.dumps([source]),
        "mark",
    ]
    if via == "menu":
        lines.append("command help.tutorials")
    else:
        # The Resources' Tutorials, under User Guide, clicked where it is.
        lines += [
            "expect-ever '^Start page resource Tutorials at ' 20",
            # Its neighbour by its command's name, the Help menu's
            # (mitcad#5576).
            "expect-ever '^Start page resource Keyboard and Mouse Overview at ' 20",
            "click-logged '^Start page resource Tutorials at '",
            "expect-log '^Start page chosen: Tutorials$' 10",
        ]
    return lines + [
        "expect-log '^Start page section: tutorials$' 20",
        "expect-log '^Library fetched: tutorials Example tutorials \\(\\) from ' 60",
        # Its card, not started; Start is its one action.
        "expect-log %s 30" % example_listed(manifest, "not started"),
        # Of the source set above: from the published repository, the default,
        # the settings were not kept.
        "expect-no-log '^Tutorials: listed .* from https://github\\.com/'",
        "wait-idle",
        "button '^Start$' tutorialStart_%s" % EXAMPLE_TUTORIAL,
        "expect-log '^Tutorials: chosen %s \\(start\\)$' 20" % EXAMPLE_TUTORIAL,
        "expect-log '^Tutorial: installed %s %s \\([0-9]+ files\\) into ' 30"
        % (EXAMPLE_TUTORIAL, re_text(manifest["version"])),
    ] + ([
        "focus-dialog '^Tutorials$' 60",
        "button '^Yes$'",
        "expect-log '^Component from Web: downloading the web browser component https://127\\.0\\.0\\.1:' 30",
        "expect-log '^Component from Web: loaded ' 180",
    ] if download else []) + [
        "expect-log '^Tutorial: opened %s ' 30" % re_text(title),
        "focus-main",
        "expect-log '^Tutorial page loaded: file:.*/%s/index\\.html \\(bridge: yes\\)$' 90" % EXAMPLE_TUTORIAL,
    ]


def example_first_step():
    """The example's first step shown, and its progress recorded (step 1 of
    its 5, mitcad#2346)."""
    return [
        # 1. Create Sketch, then the XY plane. Its button is outlined: shown
        # in the window, not under the Start page (mitcad#2168).
        "expect-log '^Guide: step sketch started: target command sketch\\.create, navigation free$' 30",
        "expect-log '^Guide: step sketch target at -?[0-9]+,-?[0-9]+ [1-9][0-9]*x[1-9][0-9]*$' 30",
        "expect-log '^Tutorial: progress %s: in progress \\(step 1 of 5\\)$' 30" % EXAMPLE_TUTORIAL,
    ]


def example_steps():
    """Each step of the example's tutorial done as its text asks, to the
    page's end and Leave Tutorial (after example_first_step)."""
    return example_sketch_steps() + example_extrude_steps() + [
        # Leave Tutorial closes the pane.
        "mark",
        "command help.leave_tutorial",
        "expect-log '^Tutorial: pane closed$' 20",
        "wait-idle",
    ]


def example_sketch_steps():
    """The example's steps 1 and 2 done (after example_first_step): the
    sketch on the XY plane with its rectangle, finished."""
    return [
        "expect-widget-property guideCallout visible true",
        # The origin's planes keep their size on the screen; zooming out
        # about a point above the view's middle brings them up and left,
        # clear of the command card that Create Sketch shows at the right
        # (the test screen is only 1024 px wide).
        "wheel 50 25 -3",
        "wait-idle",
        "mark",
        "command sketch.create",
        "expect-log '^Create Sketch: select a plane' 20",
        "expect-log '^Datum xy at ' 20",
        "click-logged '^Datum xy at '",
        "expect-log '^Sketch started on xy' 20",
        "expect-log '^Guide: step sketch done: the mode is sketch$' 20",
        "expect-log '^Tutorial page says: done sketch$' 20",
        # 2. A rectangle with 2-Point Rectangle, then Finish Sketch. The
        # corners are on multiples of 10 mm: on the layout grid, whatever
        # its step. The rectangle goes left of and below the origin: on a
        # 1024 px screen the Floating layout moves the orientation cube left
        # of the command card on the right, and the cube's arrows (shown
        # while the sketch is face on) then sit above and right of the
        # origin, where a corner at (30, 20) clicked the down arrow and
        # turned the view.
        "expect-log '^Guide: step rectangle started: target command sketch\\.finish, navigation free$' 20",
        "mark",
        "command sketch.rectangle",
        "expect-log '^Sketch tool 2-Point Rectangle' 20",
        "wait-idle",
        "sketch-click 0 0",
        "sketch-click -30 -20",
        "expect-log '^Added rectangle (30 x 20|20 x 30) mm ' 20",
        "expect-no-log '^Orientation cube arrow [a-z]+$'",
        "focus-main",
        "key Escape",
        "expect-log '^Sketch tool ended: 2-Point Rectangle' 20",
        "wait-idle",
        "expect-no-log '^Guide: command'",
        "mark",
        "command sketch.finish",
        "expect-log '^Sketch finished' 20",
        "expect-log '^Guide: step rectangle done: the mode is idle$' 20",
        "expect-log '^Tutorial page says: done rectangle$' 20",
    ]


def example_extrude_steps():
    """The example's steps 3 to 5 done, from its Extrude step shown (since
    the mark) to the page's end: the block made and the progress done."""
    return [
        # 3. Extrude, which starts with the sketch's profile.
        "expect-log '^Guide: step extrude started: target command solid\\.extrude, navigation free$' 20",
        "mark",
        "command solid.extrude",
        "expect-log '^Command Extrude started' 20",
        "expect-log '^Guide: step extrude done: the panel of solid\\.extrude opened$' 20",
        "expect-log '^Tutorial page says: done extrude$' 20",
        # 4. 20 mm as the distance.
        "expect-log '^Guide: step distance started: target input distance, navigation free$' 20",
        "mark",
        "type-in '^Panel Extrude input distance at ' '20 mm'",
        "expect-log '^Guide: step distance done: 20 mm typed into distance$' 20",
        "expect-log '^Tutorial page says: done distance$' 20",
        # 5. OK: the block, and the page's end.
        "expect-log '^Guide: step ok started: target command solid\\.extrude, navigation free$' 20",
        "mark",
        "button '^OK$'",
        "expect-log '^Guide: step ok done: command solid\\.extrude finished$' 30",
        "expect-log '^Tutorial page says: done ok$' 20",
        "expect-log '^Tutorial page says: finished$' 20",
        "expect-log '^Tutorial: progress %s: done$' 20" % EXAMPLE_TUTORIAL,
        "expect-no-log '^Guide: command'",
        "expect-model-bodies 1 12000",
    ]


# The Start page's cases (mitcad#2168): the example's tutorial opened while
# the Start page is shown, with MITCAD_START_PAGE for each (1: the page at
# launch), run in each layout.
START_PAGE_CASES = {"launch": "1", "closed": "0", "modified": "0"}
LAYOUTS = ("floating", "docked")


def start_page_workflow(case, source, manifest):
    """The example's tutorial opened from Help > Tutorials... over the Start
    page (mitcad#2168), and its steps done to its end:
      launch: the page at launch over the window's empty untitled design;
        the page is left for that design, in the same window.
      closed: the last design closed to the page (File > Close); the page is
        left for the empty design that waits under it.
      modified: a design with a block and unsaved changes under the page;
        New Design opens a window of its own for the tutorial, and the
        user's design keeps its block and its changes."""
    block = {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
                                           "corner": [0, 0], "length": 30, "width": 20, "height": 10,
                                           "operation": "new_body"}}
    if case == "launch":
        before = [
            "expect-ever '^Start page at launch: shown$' 30",
            "expect-ever '^Start page shown$' 30",
            "wait-idle",
        ]
        opened = [
            "expect-ever '^Tutorial: starts in the empty design under the Start page$' 10",
            "expect-document-windows 1",
        ]
    elif case == "closed":
        before = [
            "wait-idle",
            "mark",
            "command file.close",
            "wait-log '^Last design closed: Start page$' 20",
            "wait-log '^Start page shown$' 10",
            "wait-idle",
            "expect-document-frame-design none",
        ]
        opened = [
            "expect-ever '^Tutorial: starts in the empty design under the Start page$' 10",
            "expect-ever '^Design shown from the Start page$' 10",
            "expect-document-frame-design open",
            "expect-document-windows 1",
        ]
    elif case == "modified":
        before = [
            "wait-idle",
            "model-command '%s'" % json.dumps(block),
            "wait-idle",
            "expect-model-bodies 1 6000",
            "expect-document-modified yes",
            "capture-document-window user",
            "mark",
            "click-logged '^Ribbon tab START at '",
            "wait-log '^Start page shown$' 10",
            "wait-idle",
        ]
        opened = [
            "expect-ever '^Tutorial: starts in a new design$' 10",
            "expect-no-log '^Tutorial: starts in the empty design under the Start page$'",
            "expect-document-windows 2",
            "capture-document-window tutorial",
            "expect-document-window-active tutorial",
            "expect-model-bodies 0 0",
        ]
    else:
        raise RuntimeError("no Start page case " + case)
    # Opened over the page: never by the page's controls, never held back.
    opened.append("expect-no-log '^Guide: input held back on '")
    after = []
    if case == "modified":
        # The user's design as it was: its block, its one feature, its
        # unsaved changes; the tutorial's block in the tutorial's window.
        # The user's design is shown again with its Start page's tutorials,
        # where the card now says the tutorial is done (mitcad#2346).
        after = [
            "expect-model-bodies 1 12000",
            "mark",
            "focus-document-window user",
            "focus-main",
            "wait-idle",
            "expect-log %s 20" % example_listed(manifest, "done"),
            "expect-model-bodies 1 6000",
            "capture-model-number features '{\"query\": \"document\"}' features",
            "expect-near ${features} 1",
            "expect-document-modified yes",
        ]
    # The Start page's own Tutorials button shows the cards (mitcad#2346).
    open_lines = example_open(source, manifest, via="button")
    # The window's design choice is logged once the tutorial is installed,
    # before its page is loaded.
    split = next(i for i, line in enumerate(open_lines) if line.startswith("expect-log '^Tutorial: opened "))
    # Once its first step is shown, its card says it is in progress.
    in_progress = "expect-log %s 20" % example_listed(manifest, "in progress \\(step 1 of 5\\)")
    if case == "modified":
        # The tutorial's design is another tab of the window: the user's
        # design, with its Start page's tutorials, is out of sight, and its
        # card is read again when it shows (at the end, Done).
        progress = []
    else:
        # The tutorial took this window's design: its Start page shows the
        # tutorials again, then the design is shown again.
        progress = [
            "mark",
            "click-logged '^Ribbon tab START at '",
            "wait-log '^Start page shown$' 10",
            in_progress,
            "wait-idle",
            # The step's callout, placed at the top over the page (its
            # target out of sight), covers the design's tab in the Floating
            # title row that leave-start-page clicks: dragged clear first.
            "drag-from '^Guide: step sketch callout text at ' 0 200",
            "expect-log '^Guide: step sketch callout moved by hand to -?[0-9]+,-?[0-9]+$' 20",
            "wait-idle",
            "mark",
            "leave-start-page",
            "wait-log '^Start page hidden$' 10",
            "wait-idle",
        ]
    lines = (before + open_lines[:split + 1] + opened + open_lines[split + 1:] + example_first_step() + progress
             + example_steps() + after + ["quit"])
    return "\n".join(lines) + "\n"


def re_text(text):
    """`text` as a regular expression of its own (the test driver's quoted
    argument)."""
    if "'" in text:
        raise RuntimeError("a quote in a text the test driver matches: " + text)
    return "".join("\\" + c if c in ".^$*+?()[]{}|\\" else c for c in text)


def environment_for(directory, temporary, qt_bin=None, component=None, output=None):
    """The variables of a run with its files in `directory`, its settings in
    `temporary` and its session logs in `output` (`directory` without it)."""
    environment = dict(os.environ)
    if qt_bin:
        environment["PATH"] = qt_bin + os.pathsep + environment.get("PATH", "")
    for variable in ("SETTINGS", "AUTOSAVE", "PROJECTS", "THUMBNAIL", "CRASH"):
        environment["MITCAD_" + variable + "_DIR"] = str(Path(temporary) / variable.lower())
    own_folders(environment, temporary, output or directory)
    environment.update(MITCAD_RESULT_STORE="off", MITCAD_START_PAGE="0", MITCAD_NEW_DESIGN_VIEW="0",
                       MITCAD_LANGUAGE="en", MITCAD_NO_UPDATE_CHECK="1", QT_FORCE_STDERR_LOGGING="1",
                       MITCAD_REMEMBER_PANEL_VALUES="0", MITCAD_LOG_TYPED_TEXT="1",
                       # The places of the datums' clicks tried as a click lands
                       # (MainWindow::logDatumPlaces: clear of the cards, the
                       # command panel, the orientation cube and the guide's
                       # callout), as ui-test-lib.sh, ui-windows-lib.ps1 and
                       # the macOS wrappers' ui-macos-lib.sh have them; without
                       # it the XY plane's place is its first candidate, unchecked
                       # (mitcad#2311).
                       MITCAD_LOG_PICKS="1",
                       MITCAD_LIBRARIES_DIR=str(directory / "cache"),
                       MITCAD_TUTORIALS_DIR=str(directory / "installed"),
                       MITCAD_WEB_PROFILE_DIR=str(directory / "profile"),
                       # Never the user's installed components.
                       MITCAD_BROWSER_COMPONENTS_DIR=str(directory / "components"),
                       # The test's sources are not MitCad's public repository:
                       # their tutorials open without the browser's sandbox in
                       # this test run (mitcad#2679; run_app's
                       # allow_unsandboxed).
                       MITCAD_TEST_UNSANDBOXED_TUTORIALS="1")
    # Each run's prepare step removes the profile (or makes the run's folder
    # anew); the runs of one folder share it, and a lock of Chromium's left by
    # an earlier run, here or on another host of the test cluster, is removed
    # before each start (mitcad#2876).
    ui_web_profile.drop_locks(Path(directory) / "profile")
    # The web browser component the build made (no download).
    if component:
        environment["MITCAD_BROWSER_COMPONENT_DIR"] = str(component)
    return environment


def verify(directory):
    """The tutorials installed with their records of where they came from:
    the test's own, and the example's as the example has it."""
    installed = Path(directory) / "installed" / "two-steps"
    record = json.loads((installed / ".mitcad-tutorial-source.json").read_text(encoding="utf-8"))
    if record.get("version") != "1.0" or not (installed / "index.html").is_file():
        raise RuntimeError("the tutorial was not installed as expected: " + json.dumps(record))
    example = Path(directory) / EXAMPLE_RUN
    installed = example / "installed" / EXAMPLE_TUTORIAL
    record = json.loads((installed / ".mitcad-tutorial-source.json").read_text(encoding="utf-8"))
    given = example / "course" / "tutorials" / EXAMPLE_TUTORIAL
    manifest = json.loads((given / "tutorial.json").read_text(encoding="utf-8"))
    if (record.get("version") != manifest["version"]
            or (installed / "index.html").read_bytes() != (given / "index.html").read_bytes()):
        raise RuntimeError("the example's tutorial was not installed as expected: " + json.dumps(record))


def prepare_start_page(directory, example=None):
    """The Start page's runs (mitcad#2168): the example's repository as the
    source (source/), the driver's steps of each case (<case>.mitcad-ui) and
    a folder of its own for each case in each layout (<case>-<layout>: its
    cache, installed tutorials, profile and log), after what an earlier run
    left is removed."""
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    names = ["source"] + [case + ".mitcad-ui" for case in START_PAGE_CASES]
    names += [case + "-" + layout for case in START_PAGE_CASES for layout in LAYOUTS]
    for name in names:
        remove(directory / name)
    prepare_example(directory / "source", example)
    manifest = json.loads((directory / "source" / "course" / "tutorials" / EXAMPLE_TUTORIAL / "tutorial.json")
                          .read_text(encoding="utf-8"))
    source = (directory / "source" / "source.git").as_posix()
    for case in START_PAGE_CASES:
        (directory / (case + ".mitcad-ui")).write_text(start_page_workflow(case, source, manifest),
                                                       encoding="utf-8")
        for layout in LAYOUTS:
            (directory / (case + "-" + layout)).mkdir()
    return directory


@contextlib.contextmanager
def settings_folder(directory):
    """A folder in `directory` for one run's settings, removed after it, with
    the access rights of `directory`. Not tempfile's: on Windows Python makes
    those for administrators and their owner alone, so a run without
    administrator rights (run_unelevated) started by an administrator could
    not write a setting: the sources set were not read and a finished
    tutorial was listed as not started."""
    folder = Path(directory) / ("settings-" + secrets.token_hex(4))
    folder.mkdir()
    try:
        yield folder
    finally:
        remove(folder)


def run_app(app, directory, name, qt_bin=None, component=None, script=None, arguments=(), start_page="0",
            extra_environment=None, settings=None, allow_unsandboxed=True, cwd=None, unelevated=False,
            files=None):
    """The application with the driver's steps (<name>.mitcad-ui unless
    `script` is given), its sources and folders those of `directory` (of
    `files` when given, `directory` then only has the steps and the logs), the
    Start page at launch by `start_page` (MITCAD_START_PAGE), the variables
    of `extra_environment` and its settings file `settings` (INI text) when
    given, the test's tutorials allowed without the browser's sandbox unless
    `allow_unsandboxed` is false, in the working folder `cwd` when given
    (this process's otherwise), without administrator rights when
    `unelevated` (Windows, run_unelevated; mitcad#3504); an error when it
    fails, or when the browser started without logging its sandbox's state
    (mitcad#2679)."""
    script = script or directory / (name + ".mitcad-ui")
    files = files or directory
    with settings_folder(files) as temporary:
        environment = environment_for(files, temporary, qt_bin, component, directory)
        if not allow_unsandboxed:
            environment.pop("MITCAD_TEST_UNSANDBOXED_TUTORIALS", None)
        if settings:
            # The stored names Mitcad/Mitcad (main.cpp useStoredSettings).
            ini = Path(environment["MITCAD_SETTINGS_DIR"]) / "Mitcad" / "Mitcad.ini"
            ini.parent.mkdir(parents=True, exist_ok=True)
            ini.write_text(settings, encoding="utf-8")
        environment["MITCAD_TEST_INPUT"] = str(script)
        # The driver's own tick (mitcad#5994: the copied 100 ms tick only
        # slowed every step; the scripts wait for the page's log lines).
        environment["MITCAD_START_PAGE"] = start_page
        environment.update(extra_environment or {})
        if unelevated:
            # The source is made with this process's rights and belongs to the
            # administrators; git reads another owner's repository only where
            # its global configuration says so.
            configuration = temporary / "gitconfig"
            configuration.write_text("[safe]\n\tdirectory = *\n", encoding="utf-8")
            environment["GIT_CONFIG_GLOBAL"] = str(configuration)
        log_path = directory / (name + ".log")
        command = [app, "--ui=qt", "--no-native-dialogs", "--no-recovery", "--no-mcp", *arguments]
        started = time.time()
        with log_path.open("wb") as log:
            try:
                if unelevated:
                    result = subprocess.CompletedProcess(command, run_unelevated(command, environment, cwd, log,
                                                                                 RUN_TIMEOUT))
                else:
                    result = subprocess.run(command, env=environment, stdout=log, stderr=subprocess.STDOUT,
                                            timeout=RUN_TIMEOUT, cwd=cwd)
            except subprocess.TimeoutExpired:
                raise RuntimeError("the tutorials' UI workflow did not end in %d s: %s"
                                   % (RUN_TIMEOUT, log_path)) from None
        text = log_path.read_text(encoding="utf-8", errors="replace")
        lines = text.splitlines()
        if (result.returncode or any(line.startswith("TestDriver: FAIL") for line in lines)
                or "TestDriver: quit" not in text):
            raise RuntimeError("the tutorials' UI workflow failed (exit code %d): %s"
                               % (result.returncode, log_path))
        # The browser component's fatal checks (mitcad#2394: its message
        # router released off CEF's UI thread after CEF ended), whatever the
        # exit code says.
        fatal = [line for line in lines if ":FATAL:" in line or "Check failed:" in line]
        if fatal:
            raise RuntimeError("the application logged a fatal check: %s (%s)" % (fatal[0], log_path))
        ui_web_helpers.check(text, started, log_path, cwd)
        # The browser's sandbox named as it starts (mitcad#2679).
        if re.search(r"Component browser: CEF \S+ started from ", text):
            state = sandbox_state(text)
            if state is None:
                raise RuntimeError("the web browser started without logging its sandbox's state: %s" % log_path)
            if os.environ.get("MITCAD_TEST_EXPECT_SANDBOX") == "1" and state != "on":
                raise RuntimeError("the web browser's sandbox is off, MITCAD_TEST_EXPECT_SANDBOX wants it on: %s"
                                   % log_path)
        return text


def sandbox_state(text):
    """The web browser's sandbox as a run's log names it: "on", "off", or
    None when the log does not say (mitcad#2679)."""
    found = re.search(r"Component browser: sandbox (on|off) \(", text)
    return found.group(1) if found else None


def other_source_workflow(source, sandboxed):
    """The test's tutorial started again without the test run's allowance
    (mitcad#2679): its source is not MitCad's public repository, and was
    listed by the settings, not added through Add Source, so the user has
    not trusted it yet. Where the browser's sandbox is on it opens as it is.
    Where it is off, its first start asks with the warning in words before
    the browser starts: Cancel leaves it refused (no page, no browser);
    the next start's Trust and Open trusts the source and the tutorial
    opens without the sandbox."""
    lines = [
        "wait-idle",
        "set-setting tutorials/sources '%s'" % json.dumps([source]),
        "mark",
        "command help.tutorials",
        "expect-log '^Start page shown$' 20",
        "expect-log '^Tutorials: listed two-steps \\(Two steps\\) from .*: not started$' 60",
        "wait-idle",
        "mark",
        "button '^Start$' tutorialStart_two-steps",
        "expect-log '^Tutorials: chosen two-steps \\(start\\)$' 20",
    ]
    if sandboxed:
        lines += [
            "expect-log '^Tutorial: two-steps from another source, browser sandbox on: allowed$' 30",
            "expect-log '^Tutorial: opened Two steps ' 30",
            "expect-log '^Tutorial page loaded: file:.*/two-steps/index\\.html \\(bridge: yes\\)$' 90",
        ]
    else:
        lines += [
            "expect-log '^Tutorial: two-steps from another source, browser sandbox [^:]*: "
            "refused: the web browser runs without its sandbox here and the source is not trusted$' 30",
            "expect-log '^Tutorials: trust question: Trust the tutorials from source[?]$' 20",
            "focus-dialog '^Tutorials$' 20",
            "button '^Cancel$'",
            "focus-main",
            "expect-log '^Tutorials: trust answer: cancel$' 20",
            "expect-log '^Tutorial: two-steps not opened: its source is not trusted$' 20",
            "sleep 500",
            "expect-no-log '^Tutorial: opened '",
            "expect-no-log '^Component browser: CEF '",
            # The next start: trusted after the warning, then it opens.
            "wait-idle",
            "mark",
            "button '^Start$' tutorialStart_two-steps",
            "expect-log '^Tutorials: chosen two-steps \\(start\\)$' 20",
            "expect-log '^Tutorials: trust question: Trust the tutorials from source[?]$' 30",
            "focus-dialog '^Tutorials$' 20",
            "button '^Trust and Open$'",
            "focus-main",
            "expect-log '^Tutorials: trust answer: trusted$' 20",
            "expect-log '^Tutorial: two-steps: its source is trusted now$' 20",
            "expect-log '^Tutorial: opened Two steps ' 30",
            "expect-log '^Tutorial page loaded: file:.*/two-steps/index\\.html \\(bridge: yes\\)$' 90",
        ]
    lines.append("quit")
    return "\n".join(lines) + "\n"


def run(app, cli, directory, qt_bin=None, component=None, example=None):
    del cli  # the same arguments as the other UI tests; nothing to build here
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    with local_files(directory, "run") as files:
        run_in(app, directory, prepare(files, example), qt_bin, component)


def run_in(app, directory, files, qt_bin, component):
    """run()'s runs of the application, prepared in `files`; their logs and
    steps in `directory`."""
    beside_log(files / "tutorials.mitcad-ui", directory)
    text = run_app(app, directory, "tutorials", qt_bin, component, files=files)
    # The same tutorial without the test's allowance (mitcad#2679): opened
    # with the sandbox; without it refused until the user trusts its
    # source after the warning, then opened.
    state = sandbox_state(text)
    if state is None:
        raise RuntimeError("the tutorials' run did not log the web browser's sandbox: %s"
                           % (directory / "tutorials.log"))
    source = (files / "source.git").as_posix()
    (directory / "other-source.mitcad-ui").write_text(other_source_workflow(source, state == "on"),
                                                      encoding="utf-8")
    run_app(app, directory, "other-source", qt_bin, component, allow_unsandboxed=False, files=files)
    beside_log(files / EXAMPLE_RUN / "example.mitcad-ui", directory)
    run_app(app, directory, "example", qt_bin, component, files=files / EXAMPLE_RUN)
    beside_log(files / READING_RUN / "reading.mitcad-ui", directory)
    reading_themes(run_app(app, directory, "reading", qt_bin, component, files=files / READING_RUN),
                   directory / "reading.log")
    verify(files)
    print("PASS: Tutorials: listed and opened from Help > Tutorials..., the bridge's steps, a command refused, "
          "the steps completed with their events, no bridge outside the tutorial, Leave Tutorial frees the input; "
          "the example tutorial's steps done to its end; a page that reads the design tells a free square from "
          "a fully constrained one and a cut through from a blind pocket and a new body, and is refused a "
          "command and another design, and reads MitCad's theme as the window shows it after each Theme change; "
          "the browser's sandbox %s, so a tutorial of another source %s"
          % (state, "opens" if state == "on"
             else "is refused until its source is trusted after the warning, and then opens"))


def reading_themes(text, log_path):
    """The reading page's theme (mitcad#3792) as the app's log says the
    theme settled: on load under Theme System, the system's line at start;
    after Dark and Light, those; after System chosen again, the system's
    line then. An error naming the first that differs."""
    said = []
    system = None
    for line in text.splitlines():
        match = re.match(r"Theme: system \((light|dark)\)$", line)
        if match:
            system = match.group(1)
            continue
        match = re.match(r"Tutorial page says: theme (on load|now) (light|dark)$", line)
        if match:
            said.append((match.group(1), match.group(2), system))
    wanted = [("on load", None), ("now", "dark"), ("now", "light"), ("now", None)]
    if len(said) != len(wanted):
        raise RuntimeError("the reading page said its theme %d times, not %d: %s"
                           % (len(said), len(wanted), log_path))
    for (when, theme, system), (wanted_when, wanted_theme) in zip(said, wanted):
        expected = wanted_theme or system
        if when != wanted_when or theme != expected:
            raise RuntimeError("the reading page's theme %s was %s, the window's %s: %s"
                               % (when, theme, expected, log_path))
    print("ok   the reading page's theme: %s on load (Theme System), dark, light, then %s (System again)"
          % (said[0][1], said[3][1]))


def look_workflow(source, manifest, picture):
    """The Start page's tutorials (mitcad#2346) shown by its Tutorials button
    with the example's card, saved as `picture`; then the example started
    and the page shown again, its card in progress, saved as
    <picture>-in-progress.png."""
    stem = picture[:-4] if picture.endswith(".png") else picture
    open_lines = example_open(source, manifest, via="button")
    # The cards shown, before the card's Start.
    at = next(i for i, line in enumerate(open_lines) if line.startswith("button "))
    lines = (["expect-ever '^Start page shown$' 30", "wait-idle"] + open_lines[:at]
             + ["sleep 1000", "screenshot '%s'" % picture] + open_lines[at:] + example_first_step())
    lines += [
        "mark",
        "click-logged '^Ribbon tab START at '",
        "wait-log '^Start page shown$' 10",
        "expect-log %s 20" % example_listed(manifest, "in progress \\(step 1 of 5\\)"),
        "wait-idle",
        "sleep 1000",
        "screenshot '%s-in-progress.png'" % stem,
        "quit",
    ]
    return "\n".join(lines) + "\n"


def run_look(app, directory, qt_bin=None, component=None, example=None):
    """Pictures of the Start page's tutorials for a look (not a ctest): in
    the Floating and the Docked layout, light and dark (Qt's GTK platform
    theme on Linux, MITCAD_TEST_COLOR_SCHEME, or MitCad's own palette where
    that theme keeps its light one), as
    <directory>/tutorials-<layout>-<theme>.png and
    tutorials-<layout>-<theme>-in-progress.png; the scheme in effect checked
    in each run's log."""
    directory = prepare_start_page(directory, example)
    manifest = json.loads((directory / "source" / "course" / "tutorials" / EXAMPLE_TUTORIAL / "tutorial.json")
                          .read_text(encoding="utf-8"))
    source = (directory / "source" / "source.git").as_posix()
    for layout in LAYOUTS:
        for theme in ("light", "dark"):
            name = "look-%s-%s" % (layout, theme)
            run_directory = directory / name
            remove(run_directory)
            run_directory.mkdir()
            picture = (directory / ("tutorials-%s-%s.png" % (layout, theme))).as_posix()
            script = run_directory / (name + ".mitcad-ui")
            script.write_text(look_workflow(source, manifest, picture), encoding="utf-8")
            os.environ["MITCAD_TEST_COLOR_SCHEME"] = theme
            if sys.platform.startswith("linux"):
                os.environ["QT_QPA_PLATFORMTHEME"] = "gtk3"
            text = run_app(app, run_directory, name, qt_bin, component, script=script,
                           arguments=("--chrome=" + layout,), start_page="1")
            print("ok   %s (%s)" % (picture, scheme_in_effect(text, theme, run_directory / (name + ".log"))))


def scheme_in_effect(text, theme, log_path):
    """The app's line for the colour scheme in effect after the test asked
    for `theme` (mitcad#2404: under Xvfb the platform may keep its light
    palette, and MitCad then sets its own); an error when the scheme in
    effect is another one or the line is missing."""
    lines = [line for line in text.splitlines() if line.startswith("Colour scheme in effect: ")]
    if not lines:
        raise RuntimeError("no 'Colour scheme in effect' line for the %s pictures: %s" % (theme, log_path))
    if not lines[-1].startswith("Colour scheme in effect: %s " % theme):
        raise RuntimeError("the %s pictures were taken in another scheme (%s): %s" % (theme, lines[-1], log_path))
    return lines[-1][len("Colour scheme in effect: "):]


def run_start_page(app, cli, directory, qt_bin=None, component=None, example=None):
    """The example's tutorial opened over the Start page (mitcad#2168) in
    each case and layout, each run in a folder of its own."""
    del cli  # the same arguments as the other UI tests; nothing to build here
    directory = prepare_start_page(directory, example)
    for case, start_page in START_PAGE_CASES.items():
        for layout in LAYOUTS:
            name = case + "-" + layout
            run_app(app, directory / name, name, qt_bin, component, script=directory / (case + ".mitcad-ui"),
                    arguments=("--chrome=" + layout,), start_page=start_page)
    print("PASS: Tutorials over the Start page: at launch, after the last design closed and over a modified "
          "design, in the Floating and the Docked layout, each in an empty design of its own with Create "
          "Sketch outlined and the example tutorial done to its end; the modified design kept as it was")


# The quit runs (mitcad#2394): the layout and whether the Start page is
# shown again over the tutorial before MitCad quits.
QUIT_CASES = {"floating": False, "docked": True}


def quit_workflow(source, manifest, start_page_again):
    """The example's tutorial started from the Start page's card at launch,
    its page loaded with the bridge and its first step started (the page's
    events listener open), the Start page shown again over it when
    `start_page_again`, then MitCad quits with the tutorial pane open."""
    lines = (["expect-ever '^Start page shown$' 30", "wait-idle"] + example_open(source, manifest, via="button")
             + example_first_step() + ["wait-idle"])
    if start_page_again:
        lines += [
            "mark",
            "click-logged '^Ribbon tab START at '",
            "wait-log '^Start page shown$' 10",
            "wait-idle",
        ]
    lines += [
        # The pane still open: the tutorial was not left.
        "expect-no-log '^Tutorial: pane closed$'",
        "quit",
    ]
    return "\n".join(lines) + "\n"


def run_quit(app, cli, directory, qt_bin=None, component=None, example=None):
    """MitCad quits with a tutorial's page shown (mitcad#2394), in the
    Floating layout with the pane in front and in the Docked layout with the
    Start page shown again over it: CEF ends at the shutdown before the
    window and its tutorial pane go, and the run must end with exit code 0
    and no fatal check of the browser component in its log (run_app)."""
    del cli  # the same arguments as the other UI tests; nothing to build here
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    with local_files(directory, "quit") as files:
        remove(files / "source")
        prepare_example(files / "source", example)
        quit_runs(app, directory, files, qt_bin, component)
    print("PASS: Tutorials at quit: MitCad quits with the example tutorial's page open (Floating) and with the "
          "Start page shown over it (Docked); CEF ends before the window goes, exit code 0, no fatal check")


def quit_runs(app, directory, files, qt_bin, component):
    """run_quit's runs, their source and folders in `files`, their logs and
    steps in `directory`."""
    manifest = json.loads((files / "source" / "course" / "tutorials" / EXAMPLE_TUTORIAL / "tutorial.json")
                          .read_text(encoding="utf-8"))
    source = (files / "source" / "source.git").as_posix()
    for layout, start_page_again in QUIT_CASES.items():
        name = "quit-" + layout
        run_files = files / name
        remove(run_files)
        run_files.mkdir()
        (directory / (name + ".mitcad-ui")).write_text(quit_workflow(source, manifest, start_page_again),
                                                       encoding="utf-8")
        text = run_app(app, directory, name, qt_bin, component, arguments=("--chrome=" + layout,), start_page="1",
                       files=run_files)
        # The order the crash needed: CEF ended first, the window (and its
        # tutorial pane) went after it.
        ended = text.find("Component browser: CEF ended")
        if ended < 0 or not re.search(r"^Shutdown: window manager: \S+ destroyed", text[ended:], re.MULTILINE):
            raise RuntimeError("the run did not end CEF before the window went: %s" % (directory / (name + ".log")))


# The old-Windows run (mitcad#2802, GitHub mitcad/Mitcad#867): Windows'
# version as Chromium reads it (kernelbase.dll's version resource) older
# than Windows 10, where CEF's start ends the whole process with a fatal
# check (an int3 in its client hints' platform version). The version is
# given for the test (MITCAD_TEST_WEB_WINDOWS_VERSION), as the reported
# machine's read.
OLD_WINDOWS_VERSION = "6.2.9200.16384"


def old_windows_workflow(source, manifest):
    """A design with a block and unsaved changes; the example's tutorial
    started from its card and Component from Web opened, each refused in
    words before CEF starts; the design as it was, and a second block added
    to it."""
    block = {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
                                           "corner": [0, 0], "length": 30, "width": 20, "height": 10,
                                           "operation": "new_body"}}
    second = {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
                                            "corner": [50, 0], "length": 10, "width": 10, "height": 10,
                                            "operation": "new_body"}}
    # The driver's arguments are quoted with ': the log's apostrophes as any
    # character.
    refused = ("^Component browser: not started: Windows. version as Chromium reads it \\(kernelbase\\.dll.s "
               "version resource\\) is %s, older than Windows 10, " % re_text(OLD_WINDOWS_VERSION))
    return "\n".join([
        "wait-idle",
        "model-command '%s'" % json.dumps(block),
        "wait-idle",
        "expect-model-bodies 1 6000",
        "expect-document-modified yes",
        "set-setting tutorials/sources '%s'" % json.dumps([source]),
        "mark",
        "command help.tutorials",
        "expect-log '^Start page section: tutorials$' 20",
        "expect-log '^Library fetched: tutorials Example tutorials \\(\\) from ' 60",
        "expect-log %s 30" % example_listed(manifest, "not started"),
        "wait-idle",
        "mark",
        "button '^Start$' tutorialStart_%s" % EXAMPLE_TUTORIAL,
        "expect-log '^Tutorials: chosen %s \\(start\\)$' 20" % EXAMPLE_TUTORIAL,
        "expect-log '%s' 30" % refused,
        "focus-dialog '^Tutorials$' 20",
        "button '^OK$'",
        "focus-main",
        "expect-log '^Tutorial: %s not opened: the web browser cannot start here$' 30" % EXAMPLE_TUTORIAL,
        "sleep 500",
        "expect-no-log '^Tutorial: opened '",
        "expect-no-log '^Tutorial: starts in '",
        "expect-no-log '^Component browser: CEF '",
        # Component from Web: the same refusal, in its own words' dialog.
        "mark",
        "command insert.component_web",
        "expect-log '^Component from Web: the web browser is not started \\(Windows reads older than Windows 10\\)$' 30",
        "focus-dialog '^Component from Web$' 30",
        "button '^OK$'",
        "focus-main",
        "sleep 500",
        "expect-no-log '^Component browser: CEF '",
        # The user's design as it was, in its one window, and worked on.
        "expect-document-windows 1",
        "expect-model-bodies 1 6000",
        "expect-document-modified yes",
        "model-command '%s'" % json.dumps(second),
        "wait-idle",
        "expect-model-bodies 2 7000",
        "quit",
    ]) + "\n"


def run_old_windows(app, cli, directory, qt_bin=None, component=None, example=None):
    """MitCad on a Windows whose version Chromium reads as older than Windows
    10 (mitcad#2802): the tutorial and Component from Web are refused in
    words before CEF starts, and MitCad and the user's design go on (exit
    code 0, no fatal check: run_app)."""
    del cli  # the same arguments as the other UI tests; nothing to build here
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    for name in ("source", "old-windows", "old-windows.mitcad-ui"):
        remove(directory / name)
    prepare_example(directory / "source", example)
    manifest = json.loads((directory / "source" / "course" / "tutorials" / EXAMPLE_TUTORIAL / "tutorial.json")
                          .read_text(encoding="utf-8"))
    source = (directory / "source" / "source.git").as_posix()
    run_directory = directory / "old-windows"
    run_directory.mkdir()
    script = run_directory / "old-windows.mitcad-ui"
    script.write_text(old_windows_workflow(source, manifest), encoding="utf-8")
    run_app(app, run_directory, "old-windows", qt_bin, component, script=script,
            extra_environment={"MITCAD_TEST_WEB_WINDOWS_VERSION": OLD_WINDOWS_VERSION})
    print("PASS: Tutorials on a Windows read as older than Windows 10: the tutorial and Component from Web refused "
          "in words before the web browser starts; MitCad and the user's modified design go on, exit code 0")


# The unread-Windows run (mitcad#3346): Windows' version as Chromium reads
# it could not be read (neither kernelbase.dll's nor kernel32.dll's version
# resource), where Chromium's own check of the read ends the process. Its
# refusal is not the old-Windows one: its own log and words, the files
# tried and where the run is in the log, and the version read again at the
# next try (the tutorial's refusal, then Component from Web's).
def unread_windows_workflow(source, manifest):
    """The example's tutorial started from its card, then Component from
    Web opened, each refused as unread (not as older than Windows 10) before
    CEF starts, the version read again for the second; the design as it
    was."""
    block = {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
                                           "corner": [0, 0], "length": 30, "width": 20, "height": 10,
                                           "operation": "new_body"}}
    # The driver's arguments are quoted with ': the log's apostrophes as any
    # character.
    refused = ("^Component browser: not started: Windows. version as Chromium reads it \\(kernelbase\\.dll.s or "
               "kernel32\\.dll.s version resource\\) could not be read, ")
    tried = "^Component browser: Windows. version from no file \\(MITCAD_TEST_WEB_WINDOWS_VERSION: unread\\)$"
    run = "^Component browser: run: system file .*; program .*; working folder .*; elevated (yes|no|unknown)$"
    return "\n".join([
        "wait-idle",
        "model-command '%s'" % json.dumps(block),
        "wait-idle",
        "expect-model-bodies 1 6000",
        "set-setting tutorials/sources '%s'" % json.dumps([source]),
        "mark",
        "command help.tutorials",
        "expect-log '^Start page section: tutorials$' 20",
        "expect-log '^Library fetched: tutorials Example tutorials \\(\\) from ' 60",
        "expect-log %s 30" % example_listed(manifest, "not started"),
        "wait-idle",
        "mark",
        "button '^Start$' tutorialStart_%s" % EXAMPLE_TUTORIAL,
        "expect-log '^Tutorials: chosen %s \\(start\\)$' 20" % EXAMPLE_TUTORIAL,
        "expect-log '%s' 30" % refused,
        "expect-log '%s' 30" % tried,
        "expect-log '%s' 30" % run,
        "expect-log '^Tutorials: the web browser is not started \\(Windows. version could not be read\\)$' 30",
        "focus-dialog '^Tutorials$' 20",
        "button '^OK$'",
        "focus-main",
        "expect-log '^Tutorial: %s not opened: the web browser cannot start here$' 30" % EXAMPLE_TUTORIAL,
        "sleep 500",
        "expect-no-log 'older than Windows 10'",
        "expect-no-log '^Tutorial: opened '",
        "expect-no-log '^Component browser: CEF '",
        # Component from Web: the version read again (not kept while unread),
        # the same refusal in its own dialog.
        "mark",
        "command insert.component_web",
        "expect-log '%s' 30" % refused,
        "expect-log '^Component from Web: the web browser is not started \\(Windows. version could not be read\\)$' 30",
        "focus-dialog '^Component from Web$' 30",
        "button '^OK$'",
        "focus-main",
        "sleep 500",
        "expect-no-log 'older than Windows 10'",
        "expect-no-log '^Component browser: CEF '",
        "expect-document-windows 1",
        "expect-model-bodies 1 6000",
        "quit",
    ]) + "\n"


def run_unread_windows(app, cli, directory, qt_bin=None, component=None, example=None):
    """MitCad where Windows' version as Chromium reads it could not be read
    (mitcad#3346): the tutorial and Component from Web are refused in words
    of their own before CEF starts, the version read again at the second
    try, and MitCad goes on (exit code 0, no fatal check: run_app)."""
    del cli  # the same arguments as the other UI tests; nothing to build here
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    for name in ("source", "unread-windows", "unread-windows.mitcad-ui"):
        remove(directory / name)
    prepare_example(directory / "source", example)
    manifest = json.loads((directory / "source" / "course" / "tutorials" / EXAMPLE_TUTORIAL / "tutorial.json")
                          .read_text(encoding="utf-8"))
    source = (directory / "source" / "source.git").as_posix()
    run_directory = directory / "unread-windows"
    run_directory.mkdir()
    script = run_directory / "unread-windows.mitcad-ui"
    script.write_text(unread_windows_workflow(source, manifest), encoding="utf-8")
    run_app(app, run_directory, "unread-windows", qt_bin, component, script=script,
            extra_environment={"MITCAD_TEST_WEB_WINDOWS_VERSION": "unread"})
    print("PASS: Tutorials where Windows' version could not be read: the tutorial and Component from Web refused "
          "in words of their own before the web browser starts, the version read again at each try; MitCad goes "
          "on, exit code 0")


# The hold run (mitcad#2368): a sketch on the XY plane, the rectangle tool
# picked by a step with hold (the page shows its Continue meanwhile), then a
# rectangle drawn and the sketch finished by another step with hold, during
# which the tutorial is left.
HOLD_TUTORIAL = "hold-step"
HOLD_STEPS = [
    {"id": "sketch", "text": "Click Create Sketch, then the XY plane.", "target": {"command": "sketch.create"},
     "done": {"mode": "sketch"}},
    {"id": "tool", "text": "Pick the 2-Point Rectangle tool.", "target": {"command": "sketch.rectangle"},
     "done": {"command": "sketch.rectangle"}, "hold": True},
    {"id": "draw", "text": "Draw a rectangle, then click Finish Sketch.", "target": {"command": "sketch.finish"},
     "done": {"mode": "idle"}, "hold": True},
]

HOLD_PAGE = """<!doctype html>
<html><head><meta charset="utf-8"><title>Hold step</title></head><body>
<h1>Hold step</h1>
<p>A rectangle, with an explanation after each step.</p>
<script>
function say(text) { console.log('mitcad:tutorial:' + text); }
if (!window.mitcad) {
  say('no bridge');
} else {
  var steps = %(steps)s;
  var done = {};
  function start(index) {
    mitcad.startStep(steps[index]).then(function () { say('started ' + steps[index].id); },
                                       function (error) { say('step refused: ' + error.message); });
  }
  mitcad.on('step_done', function (event) {
    // Each step done is heard once.
    done[event.step] = (done[event.step] || 0) + 1;
    say('done ' + event.step + ' ' + done[event.step]);
    if (event.step === 'sketch') {
      start(1);
    } else if (event.step === 'tool') {
      // The explanation: the input is held until Continue starts the next step.
      mitcad.state().then(function (state) { say('holding ' + state.guide.holding); });
      var go = document.createElement('a');
      go.href = '#continue';
      go.textContent = 'Continue';
      go.onclick = function () { go.remove(); start(2); return false; };
      document.body.appendChild(go);
    }
  });
  mitcad.on('refused', function (event) { say('refused ' + event.command); });
  mitcad.on('step_left', function (event) { say('left ' + event.step + ' ' + event.reason); });
  start(0);
}
</script>
</body></html>
"""


def prepare_hold(directory):
    """The hold run's tutorials repository (a bare clone, the source) and
    the test driver's steps (hold.mitcad-ui), after what an earlier run left
    is removed."""
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    for name in ("course", "source.git", "cache", "installed", "profile", "components", "hold.mitcad-ui",
                 "hold.log"):
        remove(directory / name)
    for left in directory.glob("settings-*"):
        remove(left)
    course = directory / "course"
    tutorial = course / "tutorials" / HOLD_TUTORIAL
    tutorial.mkdir(parents=True)
    (course / "mitcad-tutorials.json").write_text(json.dumps(
        {"format": "mitcad-tutorials", "version": 1, "name": "Hold tutorials"}), encoding="utf-8")
    (tutorial / "tutorial.json").write_text(json.dumps(
        {"id": HOLD_TUTORIAL, "title": "Hold step", "language": "en", "version": "1.0", "min_mitcad": "0.1.0",
         "license": "CC0-1.0", "description": "A rectangle, with an explanation after each step.",
         "start": "index.html"}), encoding="utf-8")
    (tutorial / "index.html").write_text(HOLD_PAGE % {"steps": json.dumps(HOLD_STEPS)}, encoding="utf-8")
    git(course, "init", "-q")
    git(course, "add", "-A")
    git(course, "commit", "-q", "-m", "Hold step")
    source = directory / "source.git"
    git(directory, "clone", "-q", "--bare", str(course), str(source))
    (directory / "hold.mitcad-ui").write_text(hold_workflow(source.as_posix()), encoding="utf-8")
    return directory


def hold_workflow(source):
    """The test driver's steps of the hold run (mitcad#2368)."""
    lines = [
        "wait-idle",
        "set-setting tutorials/sources '%s'" % json.dumps([source]),
        "mark",
        "command help.tutorials",
        "expect-log '^Start page section: tutorials$' 20",
        "expect-log '^Library fetched: tutorials Hold tutorials \\(\\) from ' 60",
        "expect-log '^Tutorials: listed %s \\(Hold step\\) from .*: not started$' 30" % HOLD_TUTORIAL,
        "wait-idle",
        "mark",
        "button '^Start$' tutorialStart_%s" % HOLD_TUTORIAL,
        "expect-log '^Tutorials: chosen %s \\(start\\)$' 20" % HOLD_TUTORIAL,
        "expect-log '^Tutorial: opened Hold step ' 30",
        "focus-main",
        "expect-log '^Tutorial page loaded: file:.*/%s/index\\.html \\(bridge: yes\\)$' 90" % HOLD_TUTORIAL,
        # 1. A sketch on the XY plane: a step without hold, the input free
        # once it is done. The wheel brings the origin's planes clear of the
        # command card (example_steps).
        "expect-log '^Guide: step sketch started: target command sketch\\.create, navigation free$' 30",
        "wheel 50 25 -3",
        "wait-idle",
        "mark",
        "command sketch.create",
        "expect-log '^Create Sketch: select a plane' 20",
        "expect-log '^Datum xy at ' 20",
        "click-logged '^Datum xy at '",
        "expect-log '^Sketch started on xy' 20",
        "expect-log '^Guide: step sketch done: the mode is sketch$' 20",
        "expect-log '^Tutorial page says: done sketch 1$' 20",
        "expect-no-log '^Guide: holding input'",
        # 2. The rectangle tool picked: the step with hold is done, the page
        # hears it once and at once, the callout goes, the tool stays open.
        "expect-log '^Guide: step tool started: target command sketch\\.rectangle, navigation free$' 20",
        "mark",
        "command sketch.rectangle",
        "expect-log '^Sketch tool 2-Point Rectangle' 20",
        "expect-log '^Guide: step tool done: command sketch\\.rectangle finished$' 20",
        "expect-log '^Guide: holding input after step tool$' 20",
        "expect-log '^Tutorial page says: done tool 1$' 20",
        "expect-log '^Tutorial page says: holding true$' 20",
        "expect-widget-property guideCallout visible false",
        "focus-main",
        "wait-idle",
        # Clicks in the view with the tool open: held back, no geometry.
        "mark",
        "sketch-click 0 0",
        "sketch-click -30 -20",
        "expect-log '^Guide: input held back on the view during the hold after step tool$' 20",
        "sleep 1000",
        "wait-idle",
        "expect-no-log '^Added rectangle'",
        # A command: refused during the hold, heard by the page.
        "mark",
        "command sketch.line",
        "expect-log '^Guide: command sketch\\.line refused during the hold after step tool$' 20",
        "expect-log '^Tutorial page says: refused sketch\\.line$' 20",
        "expect-no-log '^Sketch tool Line'",
        "expect-no-log '^Tutorial page says: done tool 2$'",
        "expect-no-log '^Tutorial page says: left '",
        # The page's Continue starts the next step: the hold is released and
        # the step's action (the rectangle's clicks) runs.
        "mark",
        "invoke-widget tutorialPage clickLink 'Continue'",
        "expect-log '^Guide: hold after step tool released \\(next step\\)$' 30",
        "expect-log '^Guide: step draw started: target command sketch\\.finish, navigation free$' 30",
        "expect-log '^Tutorial page says: started draw$' 30",
        "focus-main",
        "wait-idle",
        "mark",
        "sketch-click 0 0",
        "sketch-click -30 -20",
        "expect-log '^Added rectangle (30 x 20|20 x 30) mm ' 20",
        "expect-no-log '^Guide: input held back'",
        "focus-main",
        "key Escape",
        "expect-log '^Sketch tool ended: 2-Point Rectangle' 20",
        "wait-idle",
        # 3. Finish Sketch: done with hold; a command is refused; Leave
        # Tutorial during the hold frees all input.
        "mark",
        "command sketch.finish",
        "expect-log '^Sketch finished' 20",
        "expect-log '^Guide: step draw done: the mode is idle$' 20",
        "expect-log '^Guide: holding input after step draw$' 20",
        "expect-log '^Tutorial page says: done draw 1$' 20",
        "wait-idle",
        "mark",
        "command sketch.create",
        "expect-log '^Guide: command sketch\\.create refused during the hold after step draw$' 20",
        "sleep 500",
        "expect-no-log '^Create Sketch: select a plane'",
        "mark",
        "command help.leave_tutorial",
        "expect-log '^Guide: hold after step draw released \\(leave\\)$' 20",
        "expect-log '^Tutorial: pane closed$' 20",
        "wait-idle",
        # Free again: a command runs and its pick in the view is taken.
        "mark",
        "command sketch.create",
        "expect-log '^Create Sketch: select a plane' 20",
        "expect-log '^Datum xy at ' 20",
        "click-logged '^Datum xy at '",
        "expect-log '^Sketch started on xy' 20",
        "expect-no-log '^Guide: '",
        "mark",
        "command sketch.finish",
        "expect-log '^Sketch finished' 20",
        "wait-idle",
        "quit",
    ]
    return "\n".join(lines) + "\n"


def run_hold(app, cli, directory, qt_bin=None, component=None, example=None):
    """A step with hold (mitcad#2368): done while the rectangle tool is
    open, a click in the view adds no geometry and a command is refused;
    the page's next step allows its action; Leave Tutorial during the hold
    frees all input."""
    del cli, example  # the same arguments as the other UI tests; nothing to build here
    directory = prepare_hold(directory)
    run_app(app, directory, "hold", qt_bin, component)
    print("PASS: Tutorials with hold: the step done once while the rectangle tool is open, clicks in the view "
          "and a command held back, the next step's rectangle drawn, Leave Tutorial during the hold frees the "
          "input")


# The placement runs (mitcad#2367): the run's name, its layout and whether
# the system asks for reduced motion (MITCAD_REDUCED_MOTION).
PLACEMENT_RUNS = {"place-floating": ("floating", False), "place-docked": ("docked", False),
                  "place-floating-reduced": ("floating", True)}

# The page of the placement runs' tutorial: centred for its introduction
# (after a place MitCad does not have is refused), its links move the pane,
# the step at the right asks for the body's Browser row, its end brings the
# review (centred). The count of moves would start again if the page were
# loaded again.
PLACE_PAGE = """<!doctype html>
<html><head><meta charset="utf-8"><title>Places</title></head><body>
<h1>Places</h1>
<p id="moves">No moves yet.</p>
<p><a href="#" id="left">Go to the left</a></p>
<p><a href="#" id="right">Go to the right</a></p>
<p><a href="#" id="next">Continue</a></p>
<script>
function say(text) { console.log('mitcad:tutorial:' + text); }
var moves = 0;
function place(side, then) {
  mitcad.place(side).then(function (answer) {
    moves += 1;
    document.getElementById('moves').textContent = moves + ' moves';
    say('placed ' + answer.place + ', move ' + moves);
    if (then) { then(); }
  }, function (error) { say('place refused: ' + error.message); });
}
say('page started');
mitcad.on('step_done', function (event) {
  say('done ' + event.step);
  // The step's review, centred.
  place('centre');
});
document.getElementById('left').onclick = function () { place('left'); return false; };
document.getElementById('right').onclick = function () {
  place('right', function () {
    mitcad.startStep({id: 'browser', text: 'Select the body in the Browser.', target: {browser: 'Body1'},
                      done: {pick: 'body'}})
      .then(function () { say('started browser'); }, function (error) { say('step refused: ' + error.message); });
  });
  return false;
};
// The next step's side.
document.getElementById('next').onclick = function () { place('right'); return false; };
// A place MitCad does not have, then the introduction, centred.
mitcad.place('middle').then(function () { say('middle placed'); },
                            function (error) { say('place refused: ' + error.message); place('centre'); });
</script>
</body></html>
"""


def prepare_placement(directory):
    """The placement runs' tutorials repository (a bare clone, the source)
    and each run's folder with its driver's steps (<run>/<run>.mitcad-ui),
    after what an earlier run left is removed."""
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    for name in ["course", "source.git"] + list(PLACEMENT_RUNS):
        remove(directory / name)
    course = directory / "course"
    tutorial = course / "tutorials" / "places"
    tutorial.mkdir(parents=True)
    (course / "mitcad-tutorials.json").write_text(json.dumps(
        {"format": "mitcad-tutorials", "version": 1, "name": "Test tutorials"}), encoding="utf-8")
    (tutorial / "tutorial.json").write_text(json.dumps(
        {"id": "places", "title": "Places", "language": "en", "version": "1.0", "min_mitcad": "0.1.0",
         "license": "CC0-1.0", "description": "The pane moved where each step needs it.", "start": "index.html"}),
        encoding="utf-8")
    (tutorial / "index.html").write_text(PLACE_PAGE, encoding="utf-8")
    git(course, "init", "-q")
    git(course, "add", "-A")
    git(course, "commit", "-q", "-m", "Places")
    source = directory / "source.git"
    git(directory, "clone", "-q", "--bare", str(course), str(source))
    for name, (layout, reduced) in PLACEMENT_RUNS.items():
        (directory / name).mkdir()
        steps = placement_workflow(source.as_posix(), reduced, drawing=layout == "floating" and not reduced)
        (directory / name / (name + ".mitcad-ui")).write_text(steps, encoding="utf-8")
    return directory


def placed(place, move, how):
    """The driver's steps for the page's move number `move` to `place`: the
    page heard the answer, the pane ended there (`how` the move's words in
    the log) with Leave Tutorial in sight, its middle captured (${middle},
    ${wide}: percent of the window's width), and the page not loaded again."""
    return [
        "expect-log '^Tutorial: the page places the pane %s$' 30" % place,
        "expect-log '^Tutorial page says: placed %s, move %d$' 30" % (place, move),
        "expect-log '^Tutorial: pane placed %s \\(%s\\) at ' 30" % (place, how),
        "capture middle '^Tutorial: pane placed %s .*, its middle at ([0-9]+)%% of the window' 10" % place,
        "capture wide '^Tutorial: pane placed %s .*, ([0-9]+)%% of its width wide$' 10" % place,
        "expect-widget-property tutorialLeave visible true",
        "expect-no-log '^Tutorial page (loaded|says: page started)'",
    ]


def placement_beside_drawing():
    """The pane at the right beside an open drawing (mitcad#7743), in a wide
    window and in one too narrow for the Drawings card, the drawing and the
    pane side by side."""
    clear = ["wait-idle",
             "expect-widget-property tutorialLeave visible true",
             "expect-widgets-disjoint tutorialDock drawingBar",
             "expect-widgets-disjoint tutorialDock drawingsDock",
             "expect-widgets-disjoint drawingsDock drawingBar"]
    return [
        "window-resize 1280 860",
        "model-command '%s'" % json.dumps({"cmd": "add_drawing", "size": "A3", "template": "iso"}),
        "wait-idle",
        "mark",
        "dblclick-logged '^Browser Root/Drawings/Drawing1 at '",
        "wait-log '^Drawing opened: D1 Drawing1'",
    ] + clear + ["fit-main-frame 820 760 least"] + clear


def placement_workflow(source, reduced, drawing=False):
    """The driver's steps of a placement run (mitcad#2367): the test's
    tutorial started from its card, its page placing the pane centred, at
    the left, at the right (its step's Browser row clicked and picked
    there), centred for the review and at the right for the next step, with
    `drawing` beside an open drawing too; then Leave Tutorial."""
    how = "at once" if reduced else "animated 250 ms"
    block = {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
                                           "corner": [0, 0], "length": 30, "width": 20, "height": 10,
                                           "operation": "new_body"}}
    lines = [
        "wait-idle",
        "set-setting tutorials/sources '%s'" % json.dumps([source]),
        "mark",
        "command help.tutorials",
        "expect-log '^Start page section: tutorials$' 20",
        "expect-log '^Library fetched: tutorials Test tutorials \\(\\) from ' 60",
        "expect-log '^Tutorials: listed places \\(Places\\) from .*: not started$' 30",
        "wait-idle",
        "mark",
        "button '^Start$' tutorialStart_places",
        "expect-log '^Tutorial: opened Places ' 30",
        "focus-main",
        "expect-log '^Tutorial page loaded: file:.*/places/index\\.html \\(bridge: yes\\)$' 90",
        "expect-log '^Tutorial page says: page started$' 30",
        # A place MitCad does not have is refused with the reason.
        "expect-log '^Tutorial page says: place refused: place takes \"left\", \"right\" or \"centre\"$' 30",
        # 1. The introduction, centred: most of the window, the view held.
        "expect-log '^Tutorial page says: placed centre, move 1$' 30",
        "expect-log '^Tutorial: pane placed centre \\(%s\\) at ' 30" % how,
        "capture middle '^Tutorial: pane placed centre .*, its middle at ([0-9]+)% of the window' 10",
        "capture wide '^Tutorial: pane placed centre .*, ([0-9]+)% of its width wide$' 10",
        "expect-near ${middle} 50 0 3",
        "expect-less 60 ${wide}",
        "expect-widget-property tutorialLeave visible true",
        "expect-log '^Guide: view held \\(the tutorial pane is centred\\)$' 10",
        "wait-idle",
        # A body for the step at the right, in the tutorial's own design.
        "model-command '%s'" % json.dumps(block),
        "wait-idle",
        "expect-model-bodies 1 6000",
        # 2. At the left, the view free again.
        "mark",
        "invoke-widget tutorialPage clickLink 'Go to the left'",
    ] + placed("left", 2, how) + [
        "expect-less ${middle} 50",
        "expect-log '^Guide: view free$' 10",
        "wait-idle",
        # 3. At the right with a step on the body's Browser row: the Browser
        # at the left stays in sight, its row is clicked and picked there,
        # nothing held back.
        "mark",
        "invoke-widget tutorialPage clickLink 'Go to the right'",
    ] + placed("right", 3, how) + [
        "expect-less 50 ${middle}",
        "expect-log '^Guide: step browser started: target Browser row Body1, navigation free$' 30",
        "expect-log '^Tutorial page says: started browser$' 20",
        "wait-idle",
        # The tutorial's new design has its body in its first component.
        "expect-ever '^Browser Root/(Component1:1/)?Bodies/Body1 at ' 20",
        "focus-main",
        "click-logged '^Browser Root/(Component1:1/)?Bodies/Body1 at '",
        "expect-log '^Guide: step browser done: a body picked$' 20",
        "expect-no-log '^Guide: input held back on '",
        # 4. The step done: the review, centred, the page still the same.
        "expect-log '^Tutorial page says: done browser$' 20",
    ] + placed("centre", 4, how) + [
        "expect-near ${middle} 50 0 3",
        "expect-less 60 ${wide}",
        "expect-log '^Guide: view held \\(the tutorial pane is centred\\)$' 10",
        "wait-idle",
        # 5. Continue: the next step's side.
        "mark",
        "invoke-widget tutorialPage clickLink 'Continue'",
    ] + placed("right", 5, how) + [
        "expect-less 50 ${middle}",
        "expect-log '^Guide: view free$' 10",
        "wait-idle",
    ] + (placement_beside_drawing() if drawing else []) + [
        # Leave Tutorial: the pane closes, back at the left (hidden), where
        # the next tutorial opens.
        "mark",
        "command help.leave_tutorial",
        "expect-log '^Tutorial: pane placed left \\(hidden\\)$' 20",
        "expect-log '^Tutorial: pane closed$' 20",
        "expect-widget-property tutorialDock visible false",
        "wait-idle",
        "quit",
    ]
    return "\n".join(lines) + "\n"


def run_placement(app, cli, directory, qt_bin=None, component=None, example=None):
    """The tutorial pane's places (mitcad#2367): each placement run in a
    folder of its own, in its layout, with reduced motion or without it."""
    del cli, example  # the same arguments as the other UI tests
    directory = prepare_placement(directory)
    for name, (layout, reduced) in PLACEMENT_RUNS.items():
        run_app(app, directory / name, name, qt_bin, component, arguments=("--chrome=" + layout,),
                extra_environment={"MITCAD_REDUCED_MOTION": "1" if reduced else "0"})
    print("PASS: Tutorial pane places: a page's place refused for a name MitCad does not have; centred, at the "
          "left, at the right with a Browser row picked there, centred for the review and at the right for the "
          "next step, in the Floating and the Docked layout, animated and at once with reduced motion; Leave "
          "Tutorial in sight in every place, the page never loaded again, the pane back at the left when left")


def prepare_hints(directory):
    """The hints' run (mitcad#2366): a tutorials repository of the test's own
    with the hints' tutorial (HINTS_PAGE) as the source, and the driver's
    steps (hints.mitcad-ui), after what an earlier run left is removed."""
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    for name in ("course", "source.git", "cache", "installed", "profile", "components", "hints.mitcad-ui",
                 "hints.log"):
        remove(directory / name)
    for left in directory.glob("settings-*"):
        remove(left)
    course = directory / "course"
    tutorial = course / "tutorials" / "hints"
    tutorial.mkdir(parents=True)
    (course / "mitcad-tutorials.json").write_text(json.dumps(
        {"format": "mitcad-tutorials", "version": 1, "name": "Hint tutorials"}), encoding="utf-8")
    (tutorial / "tutorial.json").write_text(json.dumps(
        {"id": "hints", "title": "Hints", "language": "en", "version": "1.0", "min_mitcad": "0.1.0",
         "license": "CC0-1.0", "description": "Hints over the step's target.", "start": "index.html"}),
        encoding="utf-8")
    (tutorial / "index.html").write_text(HINTS_PAGE, encoding="utf-8")
    git(course, "init", "-q")
    git(course, "add", "-A")
    git(course, "commit", "-q", "-m", "Hints")
    source = directory / "source.git"
    git(directory, "clone", "-q", "--bare", str(course), str(source))
    (directory / "hints.mitcad-ui").write_text(hints_workflow(source.as_posix()), encoding="utf-8")
    return directory


def hints_workflow(source):
    """The driver's steps of the hints' run: the learner's keys and gestures
    read by the page, the mouse's and the trackpad's each on its own, and
    read again after the scheme and a key changed (mitcad#2439); the Browser-row step's demonstration over the row
    after the page's delay, a click held back on the timeline heard by the
    page and its hint at once, stopped by the page, and the learner's own
    click through the playing hint completing the step; the orbit step's
    demonstration of the configured gesture with its key held, ended by
    Leave Tutorial."""
    block = {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
                                           "corner": [0, 0], "length": 30, "width": 20, "height": 10,
                                           "operation": "new_body"}}
    lines = [
        "wait-idle",
        "set-setting tutorials/sources '%s'" % json.dumps([source]),
        "mark",
        "command help.tutorials",
        "expect-log '^Start page section: tutorials$' 20",
        "expect-log '^Library fetched: tutorials Hint tutorials \\(\\) from ' 60",
        "expect-log '^Tutorials: listed hints \\(Hints\\) from .*: not started$' 30",
        "wait-idle",
        "mark",
        "button '^Start$' tutorialStart_hints",
        "expect-log '^Tutorial: opened Hints ' 30",
        "expect-log '^Start page hidden$' 10",
        "focus-main",
        "expect-log '^Tutorial page loaded: file:.*/hints/index\\.html \\(bridge: yes\\)$' 90",
        # The learner's keys and gestures: View Front's default key, an
        # unknown command refused, Alt + left orbits (the run's settings).
        "expect-log '^Tutorial page says: shortcut view\\.front 1$' 30",
        "expect-log '^Tutorial page says: shortcut refused: MitCad has no command no\\.such$' 30",
        "expect-log '^Tutorial page says: navigation orbit left\\+alt$' 30",
        # Each device on its own (mitcad#2439): with Alt + left, pressing
        # the pad with Alt orbits, the slide and the pinch zoom.
        "expect-log '^Tutorial page says: controls key 1$' 30",
        "expect-log '^Tutorial page says: controls (?:linux|windows|macos): mouse orbit left\\+alt, "
        "mouse zoom right\\+alt wheel, trackpad orbit drag\\+alt, trackpad pan none, "
        "trackpad zoom slide pinch$' 30",
        # No step shown: no demonstration.
        "expect-log '^Tutorial page says: demonstration refused: No guide step is shown' 30",
        "expect-no-log '^Guide: demonstration on step '",
        # The scheme and View Front's key changed while the tutorial runs
        # (mitcad#2439): the page's next calls answer with them, no restart.
        "mark",
        "view-navigation trackpad",
        "expect-log '^View navigation: trackpad$' 20",
        "set-setting shortcuts/view.front Ctrl+Shift+F",
        "invoke-widget tutorialPage clickLink 'Read the controls'",
        "expect-log '^Tutorial page says: controls key Ctrl\\+Shift\\+F$' 30",
        "expect-log '^Tutorial page says: controls (?:linux|windows|macos): mouse orbit left\\+alt middle\\+shift right, "
        "mouse zoom wheel, trackpad orbit slide\\+alt drag\\+alt, trackpad pan slide drag\\+shift\\+alt, "
        "trackpad zoom slide\\+shift slide\\+ctrl pinch$' 30",
        # Back to the run's scheme for the orbit step below.
        "view-navigation alt-buttons",
        "expect-log '^View navigation: alt-buttons$' 20",
        # A body, whose Browser row the step names.
        "mark",
        "model-command '%s'" % json.dumps(block),
        "wait-idle",
        "expect-model-bodies 1 6000",
        "expect-log '^Browser Root/(?:[^ ]+/)?Bodies/Body1 at ' 20",
        "expect-ever '^Timeline Box1 at ' 20",
        # The Browser-row step; after the page's own delay its hint plays once
        # over the row: the mouse glides to the row's middle and clicks with
        # its left button there.
        "invoke-widget tutorialPage clickLink 'Start the Browser step'",
        "expect-log '^Guide: step row started: target Browser row Body1, navigation free$' 30",
        "expect-log '^Tutorial page says: started row$' 20",
        "expect-log '^Guide: demonstration on step row started: 4 frames, played once, "
        "\"Click Body1 with the left button\"$' 20",
        "expect-widget-property guideDemonstration visible true",
        "expect-log '^Guide: demonstration frame 1 at -?[0-9]+,-?[0-9]+ \\(outside the target\\)$' 20",
        "expect-log '^Guide: demonstration frame 3 at [0-9]+,[0-9]+ \\(in the target\\)$' 20",
        "capture hintY '^Guide: demonstration frame 3 at [0-9]+,([0-9]+) '",
        "capture rowY '^Browser Root/(?:[^ ]+/)?Bodies/Body1 at [0-9]+,([0-9]+)$'",
        "expect-near ${hintY} ${rowY} 0 3",
        "expect-log '^Guide: demonstration on step row ended \\(played\\)$' 20",
        "expect-log '^Tutorial page says: demonstration ended row played$' 20",
        "expect-widget-property guideDemonstration visible false",
        # The hint shows; it does not do the step.
        "expect-no-log '^Guide: step row done'",
        "expect-widget-property guideCallout visible true",
        # A click held back on the timeline: the page hears it and shows the
        # hint at once, until it stops it.
        "mark",
        "click-logged '^Timeline Box1 at '",
        "expect-log '^Guide: input held back on timelineDock during step row$' 20",
        "expect-log '^Tutorial page says: held timeline click left$' 20",
        "expect-log '^Guide: demonstration on step row started: 4 frames, until stopped, ' 20",
        "expect-log '^Guide: demonstration frame 1 at ' 20",
        "expect-no-log '^Guide: step row done'",
        "mark",
        "invoke-widget tutorialPage clickLink 'Stop the hint'",
        "expect-log '^Guide: demonstration on step row ended \\(stopped\\)$' 20",
        "expect-log '^Tutorial page says: stopped true$' 20",
        "expect-log '^Tutorial page says: demonstration ended row stopped$' 20",
        "expect-widget-property guideDemonstration visible false",
        # Shown again; the learner's own click on the row, through the
        # playing hint, does the step and ends the hint.
        "mark",
        "invoke-widget tutorialPage clickLink 'Show the hint'",
        "expect-log '^Guide: demonstration on step row started: 4 frames, until stopped, ' 20",
        "expect-log '^Guide: demonstration frame 1 at ' 20",
        "click-logged '^Browser Root/(?:[^ ]+/)?Bodies/Body1 at '",
        "expect-log '^Guide: demonstration on step row ended \\(step\\)$' 20",
        "expect-log '^Guide: step row done: a body picked$' 20",
        "expect-log '^Tutorial page says: done row \\{\"pick\":\"body\"\\}$' 20",
        # The orbit step: the configured gesture, Alt held with the left
        # button, played over the view until the step ends.
        "expect-log '^Guide: step orbit started: target the view, navigation free$' 20",
        "expect-log '^Tutorial page says: orbit gesture left\\+alt$' 20",
        "expect-log '^Guide: demonstration on step orbit started: 3 frames, until stopped, "
        "\"Hold Alt and drag with the left button\"$' 20",
        "expect-log '^Guide: demonstration frame 2 at [0-9]+,[0-9]+ \\(in the target\\)$' 20",
        "expect-log '^Guide: demonstration frame 3 at [0-9]+,[0-9]+ \\(in the target\\)$' 20",
        "expect-widget-property guideDemonstration visible true",
        "mark",
        "command help.leave_tutorial",
        "expect-log '^Guide: demonstration on step orbit ended \\(step\\)$' 20",
        "expect-log '^Guide: step orbit left \\(leave\\)$' 20",
        "expect-log '^Tutorial: pane closed$' 20",
        "expect-widget-property guideDemonstration visible false",
        "wait-idle",
        "quit",
    ]
    return "\n".join(lines) + "\n"


def run_hints(app, cli, directory, qt_bin=None, component=None):
    """The tutorials' hints (mitcad#2366) in one run, its settings choosing
    Alt + left to orbit."""
    del cli  # the same arguments as the other UI tests; nothing to build here
    directory = prepare_hints(directory)
    run_app(app, directory, "hints", qt_bin, component, settings=HINTS_SETTINGS)
    print("PASS: Tutorial hints: the learner's keys and gestures read, per device, and read again after the "
          "scheme and a key changed; the Browser-row step's demonstration over "
          "the row, a held click heard by the page, the hint stopped, only the learner's click doing the step; "
          "the orbit step's demonstration of Alt + left until Leave Tutorial")


# The resume run (mitcad#2610, GitHub mitcad/Mitcad#758): the example's
# tutorial left after its sketch and again during its Extrude, each time
# continued from its card.
RESUME_RUN = "resume"


def example_continue(manifest, left, offered):
    """Help > Tutorials... after the example was left at step `left`: its
    card in progress, its Continue goes on in the design it was left in
    (no new design), and its page offers the step that design is ready for
    (`offered`: the page's words, a regular expression), whose button is
    pressed (the mark before it)."""
    return [
        "mark",
        "command help.tutorials",
        "expect-log '^Start page section: tutorials$' 20",
        "expect-log %s 30" % example_listed(manifest, "in progress \\(step %d of 5\\)" % left),
        "wait-idle",
        "button '^Continue$' tutorialStart_%s" % EXAMPLE_TUTORIAL,
        "expect-log '^Tutorials: chosen %s \\(continue\\)$' 20" % EXAMPLE_TUTORIAL,
        "expect-log '^Tutorial: continues in the design it was left in$' 30",
        "expect-log '^Tutorial: opened %s ' 30" % re_text(manifest["title"]),
        "expect-log '^Start page hidden$' 10",
        "expect-no-log '^Tutorial: starts in '",
        "expect-document-windows 1",
        "focus-main",
        "expect-log '^Tutorial page loaded: file:.*/%s/index\\.html \\(bridge: yes\\)$' 90" % EXAMPLE_TUTORIAL,
        "expect-log '^Tutorial page says: offered to continue at %s$' 30" % offered,
        # No step until the learner chooses.
        "expect-no-log '^Guide: step [a-z]+ started: '",
        "wait-idle",
        "mark",
        "invoke-widget tutorialPage clickLink 'Continue at step 3'",
    ]


def example_back_and_again(manifest):
    """After the example's end: Back to Tutorials leaves it and shows the
    tutorials list, where its card says Done; Start Again starts it from
    the beginning in a design of its own (the one under the page has the
    block), at its first step, with no offer to continue."""
    title = manifest["title"]
    return [
        "mark",
        "invoke-widget tutorialPage clickLink 'Back to Tutorials'",
        "expect-log '^Tutorial page says: back to the tutorials$' 20",
        "expect-log '^Tutorial bridge: show_tutorials$' 20",
        "expect-log '^Tutorial: pane closed$' 20",
        "expect-log '^Start page section: tutorials$' 20",
        "expect-log %s 30" % example_listed(manifest, "done"),
        "wait-idle",
        "mark",
        "button '^Start Again$' tutorialStart_%s" % EXAMPLE_TUTORIAL,
        "expect-log '^Tutorials: chosen %s \\(start again\\)$' 20" % EXAMPLE_TUTORIAL,
        "expect-log '^Tutorial: starts in a new design$' 30",
        "expect-no-log '^Tutorial: continues '",
        "expect-log '^Tutorial: opened %s ' 30" % re_text(title),
        "focus-main",
        "expect-log '^Tutorial page loaded: file:.*/%s/index\\.html \\(bridge: yes\\)$' 90" % EXAMPLE_TUTORIAL,
    ] + example_first_step() + [
        "expect-no-log '^Tutorial page says: offered to continue '",
        "expect-no-log '^Tutorial page says: finished before$'",
    ]


def resume_workflow(source, manifest):
    """The driver's steps of the resume run, one lesson in one design:
    left after the sketch, at step 3 (Extrude); Continue goes on in that
    design at Extrude; left again during Extrude, at step 4 with its panel
    open, which the learner then closes; Continue goes on at Extrude again
    (the panel closed), and the part is finished; then Back to Tutorials,
    the card Done, and Start Again from step 1."""
    leave = ["mark", "command help.leave_tutorial"]
    lines = ["wait-idle"] + example_open(source, manifest) + example_first_step() + example_sketch_steps()
    lines += [
        "expect-log '^Guide: step extrude started: target command solid\\.extrude, navigation free$' 20",
        "expect-log '^Tutorial: progress %s: in progress \\(step 3 of 5\\)$' 20" % EXAMPLE_TUTORIAL,
    ] + leave + [
        "expect-log '^Guide: step extrude left \\(leave\\)$' 20",
        "expect-log '^Tutorial: pane closed$' 20",
        "wait-idle",
    ]
    lines += example_continue(manifest, 3, "3, left at 3 \\(rectangle\\)")
    lines += [
        "expect-log '^Guide: step extrude started: target command solid\\.extrude, navigation free$' 20",
        "mark",
        "command solid.extrude",
        "expect-log '^Command Extrude started' 20",
        "expect-log '^Guide: step extrude done: the panel of solid\\.extrude opened$' 20",
        "expect-log '^Guide: step distance started: target input distance, navigation free$' 20",
        "expect-log '^Tutorial: progress %s: in progress \\(step 4 of 5\\)$' 20" % EXAMPLE_TUTORIAL,
    ] + leave + [
        "expect-log '^Guide: step distance left \\(leave\\)$' 20",
        "expect-log '^Tutorial: pane closed$' 20",
        "expect-widget-property guideCallout visible false",
        # The learner closes the panel the lesson left open.
        "key Escape",
        "expect-log '^Command Extrude cancelled' 20",
        "wait-idle",
        "expect-model-bodies 0 0",
    ]
    lines += example_continue(manifest, 4, "3, left at 4 \\(rectangle\\)")
    lines += example_extrude_steps()
    lines += example_back_and_again(manifest)
    return "\n".join(lines + ["quit"]) + "\n"


def prepare_resume(directory, files, example=None):
    """The resume run (mitcad#2610): the example's repository as the source
    (source/ in `files`), the driver's steps (resume.mitcad-ui in
    `directory`) and the run's own folder in `files`, after what an earlier
    run left is removed."""
    for path in (directory / "source", directory / RESUME_RUN, directory / (RESUME_RUN + ".mitcad-ui")):
        remove(path)
    prepare_example(files / "source", example)
    manifest = json.loads((files / "source" / "course" / "tutorials" / EXAMPLE_TUTORIAL / "tutorial.json")
                          .read_text(encoding="utf-8"))
    source = (files / "source" / "source.git").as_posix()
    (directory / (RESUME_RUN + ".mitcad-ui")).write_text(resume_workflow(source, manifest), encoding="utf-8")
    (files / RESUME_RUN).mkdir()


def run_resume(app, cli, directory, qt_bin=None, component=None, example=None):
    """The example's tutorial left twice and continued (mitcad#2610), in one
    run of the application; its steps and its log stay in `directory`."""
    del cli  # the same arguments as the other UI tests; nothing to build here
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    with local_files(directory, "resume") as files:
        prepare_resume(directory, files, example)
        run_app(app, directory, RESUME_RUN, qt_bin, component, files=files / RESUME_RUN)
    print("PASS: Tutorials continued: the example left after its sketch and again during its Extrude, each time "
          "continued from its card in the design it was left in at Extrude, and finished; Back to Tutorials shows "
          "its card Done, and Start Again starts it from its first step in a design of its own")


# The input hint's runs (mitcad#3841, follow-up of mitcad#3801): a page's
# demonstration over a command panel's input that the learner scrolls out of
# the panel's view and back, once in each layout.
INPUT_HINT_TUTORIAL = "input-hint"
INPUT_HINT_LAYOUTS = ("floating", "docked")

# The input hint's page: its link starts a step on Extrude's Operation and
# plays its own mouse over it until the step ends; its other link ends the
# step.
INPUT_HINT_PAGE = r"""<!doctype html>
<html><head><meta charset="utf-8"><title>Input hint</title></head><body>
<h1>Input hint</h1>
<p><a href="#op" id="op">Start the Operation step</a></p>
<p><a href="#end" id="end">End the step</a></p>
<script>
function say(text) { console.log('mitcad:tutorial:' + text); }
// The page's own mouse, its left button lit or not.
function mouse(lit) {
  var body = '<rect x="1" y="1" width="30" height="44" rx="14" fill="#ffffff" stroke="#202020" stroke-width="2"/>' +
    '<line x1="16" y1="1" x2="16" y2="18" stroke="#202020" stroke-width="2"/>' +
    '<line x1="1" y1="18" x2="31" y2="18" stroke="#202020" stroke-width="2"/>' +
    (lit ? '<rect x="3" y="3" width="12" height="14" rx="3" fill="#2a9d5c"/>' : '');
  return 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="32" ' +
    'height="46">' + body + '</svg>');
}
// The mouse comes from below right, clicks Operation with its left button
// and lets go, until the step ends.
var hint = {label: 'Click Operation with the left button', repeat: 0, pause: 400, frames: [
  {image: mouse(false), offset: [70, 50], ms: 500},
  {image: mouse(false), move: true, ms: 700},
  {image: mouse(true), ms: 500},
  {image: mouse(false), ms: 400}]};
var step = {id: 'op', text: 'Choose New Body.', target: {input: 'operation'}};
if (!window.mitcad) {
  say('no bridge');
} else {
  mitcad.on('demonstration_ended', function (event) {
    say('demonstration ended ' + event.step + ' ' + event.reason);
  });
  document.getElementById('op').onclick = function () {
    mitcad.startStep(step).then(function () {
      say('started op');
      return mitcad.demonstrate(hint);
    }).then(function () { say('demonstrating'); },
            function (error) { say('refused: ' + error.message); });
    return false;
  };
  document.getElementById('end').onclick = function () {
    mitcad.endStep().then(function () { say('ended op'); },
                          function (error) { say('end refused: ' + error.message); });
    return false;
  };
  say('page ready');
}
</script>
</body></html>
"""


def prepare_input_hint(directory):
    """The input hint's runs (mitcad#3841): a tutorials repository of the
    test's own with the input hint's tutorial (INPUT_HINT_PAGE), a bare
    clone of it as the source, and each layout's folder with its driver's
    steps (<layout>/<layout>.mitcad-ui), after what an earlier run left is
    removed."""
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    for name in ["course", "source.git"] + list(INPUT_HINT_LAYOUTS):
        remove(directory / name)
    course = directory / "course"
    tutorial = course / "tutorials" / INPUT_HINT_TUTORIAL
    tutorial.mkdir(parents=True)
    (course / "mitcad-tutorials.json").write_text(json.dumps(
        {"format": "mitcad-tutorials", "version": 1, "name": "Input hint tutorials"}), encoding="utf-8")
    (tutorial / "tutorial.json").write_text(json.dumps(
        {"id": INPUT_HINT_TUTORIAL, "title": "Input hint", "language": "en", "version": "1.0",
         "min_mitcad": "0.1.0", "license": "CC0-1.0", "description": "A hint over a panel's input.",
         "start": "index.html"}), encoding="utf-8")
    (tutorial / "index.html").write_text(INPUT_HINT_PAGE, encoding="utf-8")
    git(course, "init", "-q")
    git(course, "add", "-A")
    git(course, "commit", "-q", "-m", "Input hint")
    source = directory / "source.git"
    git(directory, "clone", "-q", "--bare", str(course), str(source))
    for layout in INPUT_HINT_LAYOUTS:
        (directory / layout).mkdir()
        (directory / layout / (layout + ".mitcad-ui")).write_text(input_hint_workflow(source.as_posix()),
                                                                   encoding="utf-8")
    return directory


def input_hint_at_operation():
    """The driver's steps that check the demonstration's frame on the
    field (the mouse's click, frame 3, at the middle of the target): logged
    in the target, and at Operation's last logged place since the mark
    (both in the top window's coordinates)."""
    return [
        "expect-log '^Guide: demonstration frame 3 at [0-9]+,[0-9]+ \\(in the target\\)$' 20",
        "capture hintX '^Guide: demonstration frame 3 at ([0-9]+),[0-9]+ '",
        "capture hintY '^Guide: demonstration frame 3 at [0-9]+,([0-9]+) '",
        "capture placeX '^Panel Extrude input operation at ([0-9]+),[0-9]+$'",
        "capture placeY '^Panel Extrude input operation at [0-9]+,([0-9]+)$'",
        "expect-near ${hintX} ${placeX} 0 3",
        "expect-near ${hintY} ${placeY} 0 3",
    ]


def input_hint_workflow(source):
    """The driver's steps of an input hint run (mitcad#3841): the test's
    tutorial started from its card; in its design a sketch with a rectangle
    that Extrude takes; Extrude opened in a low window (1280 x 520) with its
    panel taller (Start Offset, Two Sides) and its page scrolled to its end,
    so that Operation (right below Profiles, mitcad#5244) is above the page's
    view, as tools/ui-guide-input-view-test.sh has it. The page's step on
    Operation brings the field into view once and its demonstration plays on
    the field; the learner scrolls the page back down to its end: the
    demonstration waits (no frame drawn, not ended) and the guide
    does not scroll the page back; the learner scrolls Operation into view:
    the demonstration plays on the field again. The page ends the step, which
    ends the demonstration; Leave Tutorial."""
    rectangle = {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30}
    lines = [
        "wait-idle",
        "set-setting tutorials/sources '%s'" % json.dumps([source]),
        "mark",
        "command help.tutorials",
        "expect-log '^Start page section: tutorials$' 20",
        "expect-log '^Library fetched: tutorials Input hint tutorials \\(\\) from ' 60",
        "expect-log '^Tutorials: listed %s \\(Input hint\\) from .*: not started$' 30" % INPUT_HINT_TUTORIAL,
        "wait-idle",
        "mark",
        "button '^Start$' tutorialStart_%s" % INPUT_HINT_TUTORIAL,
        "expect-log '^Tutorial: opened Input hint ' 30",
        "focus-main",
        "expect-log '^Tutorial page loaded: file:.*/%s/index\\.html \\(bridge: yes\\)$' 90" % INPUT_HINT_TUTORIAL,
        "expect-log '^Tutorial page says: page ready$' 30",
        "window-resize 1280 800",
        "wait-idle",
        # A sketch with a rectangle in the tutorial's own design; Extrude
        # takes it as its profile.
        "mark",
        "model-command '{\"cmd\":\"sketch.create\"}'",
        "model-command '%s'" % json.dumps(rectangle),
        "wait-idle",
        "mark",
        "command solid.extrude",
        "expect-log '^Command Extrude started' 10",
        "wait-log '^Extrude Profiles: 1 profile' 20",
        "wait-log '^Panel Extrude input operation at ' 20",
        "wait-idle",
        # A low window, a taller panel, its page scrolled to its end (its
        # last row, Profile Offset, shown): Operation above the page's view
        # (right below Profiles since mitcad#5244, so the page's top shows
        # it).
        "window-resize 1280 520",
        "wait-idle",
        "qt-choice input_start 'Offset'",
        "wait-idle",
        "qt-choice input_direction 'Two Sides'",
        "wait-idle",
        "reveal-widget input_profile_offset",
        "wait-idle",
        "sleep 600",
        # 1. The page's step on Operation: the field brought into view once
        # as the step starts, and the page's demonstration plays on it.
        "mark",
        "invoke-widget tutorialPage clickLink 'Start the Operation step'",
        "expect-log '^Guide: step op started: target input operation, ' 30",
        "expect-log '^Tutorial page says: started op$' 20",
        "expect-log '^Panel Extrude input operation scrolled into view$' 10",
        "expect-log '^Guide: step op target at -?[0-9]+,-?[0-9]+ [0-9]+x[0-9]+$' 10",
        "expect-log '^Guide: demonstration on step op started: 4 frames, until stopped, "
        "\"Click Operation with the left button\"$' 20",
        "expect-log '^Tutorial page says: demonstrating$' 20",
        "expect-widget-property guideDemonstration visible true",
    ] + input_hint_at_operation() + [
        "wait-idle",
        # 2. The learner scrolls the page back down: Operation out of the
        # page's view, the demonstration waits for it (its frames cleared)
        # and goes on, and the guide leaves the page where the learner put
        # it.
        "mark",
        "reveal-widget input_profile_offset",
        "expect-log '^Guide: step op target not shown$' 10",
        "expect-log '^Guide: demonstration on step op waits for its target$' 10",
        "wait-idle",
        # Longer than the hint's round (2.1 s and its pause): no frame drawn
        # anywhere while Operation is out of view.
        "mark",
        "sleep 3500",
        "expect-no-log '^Guide: demonstration frame '",
        "expect-no-log '^Guide: demonstration on step op ended'",
        "expect-no-log '^Tutorial page says: demonstration ended'",
        "expect-no-log '^Panel Extrude input operation scrolled into view$'",
        "expect-no-log '^Guide: step op target at '",
        # 3. The learner scrolls Operation into view: the demonstration plays
        # on the field again, the same demonstration (not started anew).
        "mark",
        "reveal-widget input_operation",
        "expect-log '^Guide: step op target at -?[0-9]+,-?[0-9]+ [0-9]+x[0-9]+$' 10",
    ] + input_hint_at_operation() + [
        "expect-no-log '^Guide: demonstration on step op (started|ended)'",
        "expect-no-log '^Panel Extrude input operation scrolled into view$'",
        "wait-idle",
        # The page ends the step: the demonstration ends with it.
        "mark",
        "invoke-widget tutorialPage clickLink 'End the step'",
        "expect-log '^Guide: demonstration on step op ended \\(step\\)$' 20",
        "expect-log '^Guide: step op left \\(ended\\)$' 20",
        "expect-log '^Tutorial page says: demonstration ended op step$' 20",
        "expect-log '^Tutorial page says: ended op$' 20",
        "expect-widget-property guideDemonstration visible false",
        "wait-idle",
        "focus-main",
        "key Escape",
        "wait-idle",
        "mark",
        "command help.leave_tutorial",
        "expect-log '^Tutorial: pane closed$' 20",
        "wait-idle",
        "quit",
    ]
    return "\n".join(lines) + "\n"


def run_input_hint(app, cli, directory, qt_bin=None, component=None):
    """A page's demonstration on a panel's input scrolled out of view and
    back (mitcad#3841), in the Floating and the Docked layout, each in a run
    of its own."""
    del cli  # the same arguments as the other UI tests; nothing to build here
    directory = prepare_input_hint(directory)
    for layout in INPUT_HINT_LAYOUTS:
        run_app(app, directory / layout, layout, qt_bin, component, arguments=("--chrome=" + layout,))
    print("PASS: Tutorial hint on a panel's input: the demonstration on Extrude's Operation brought into view as "
          "its step starts, waiting with no frame while the learner scrolls the field out of the panel's view, "
          "and on the field again when it is scrolled back, in the Floating and the Docked layout")


# The held OK's runs (mitcad#3862, GitHub mitcad/Mitcad#1316): the
# tutorial's name and the layouts, each a run of its own.
HOLD_COMMIT_TUTORIAL = "hold-commit"
HOLD_COMMIT_LAYOUTS = ("floating", "docked")

# The held OK's tutorial: one step on the panel's OK with holdCommit. The
# page reads the panel (state().panel) while the learner sets it up: it
# notes Distance at 30 mm while Extent is Distance (Distance is hidden at
# All), and once Extent is All and Operation Cut as well it releases the
# hold. Each held attempt is said with the panel's inputs it carried and
# the design's last extrude (unchanged), and asks for Cut when Operation is
# not Cut. Once done, the page says what was made.
HOLD_COMMIT_PAGE = r"""<!doctype html>
<html><head><meta charset="utf-8"><title>Held OK</title></head><body>
<h1>Held OK</h1>
<p id="ask">Set Distance to 30 mm, Operation to Cut and Extent to All, then click OK.</p>
<p><a href="#cut" id="cut">Start the Cut step</a></p>
<script>
function say(text) { console.log('mitcad:tutorial:' + text); }
var step = {id: 'cut', text: 'Set Distance to 30 mm, Operation to Cut and Extent to All, then click OK.',
            target: {panel_button: 'ok'}, holdCommit: true, done: {command: 'solid.extrude'}};
var distanceSeen = false, released = false, lastSaid = '';
function inputsText(inputs) {
  return 'distance=' + (inputs.distance === undefined ? 'hidden' : inputs.distance) + ' extent=' + inputs.extent
      + ' operation=' + inputs.operation;
}
function lastExtrude(what) {
  mitcad.query({query: 'feature', type: 'extrude'}).then(function (feature) {
    say(what + ' ' + feature.uid + ' ' + feature.operation + ' ' + feature.extent.type);
  }, function (error) { say(what + ' refused: ' + error.message); });
}
// The panel as the learner sets it up: Distance noted while Extent is
// Distance; the hold released once all three are as the step asks.
function check(panel) {
  if (!panel || panel.command !== 'solid.extrude') {
    return;
  }
  var inputs = panel.inputs;
  if (inputs.extent === 'distance' && inputs.distance === '30 mm' && !distanceSeen) {
    distanceSeen = true;
    say('distance checked');
  }
  if (distanceSeen && inputs.extent === 'through_all' && inputs.operation === 'cut' && !released) {
    released = true;
    mitcad.releaseHold().then(function (state) { say('released ' + state.commit_hold); },
                              function (error) { say('release refused: ' + error.message); });
  }
}
function poll() {
  mitcad.state().then(function (state) {
    var panel = state.panel;
    var text = panel ? panel.command + ' ' + inputsText(panel.inputs) : 'none';
    if (text !== lastSaid) {
      lastSaid = text;
      say('panel ' + text);
    }
    check(panel);
  }, function (error) { say('state refused: ' + error.message); });
}
if (!window.mitcad) {
  say('no bridge');
} else {
  mitcad.on('commit_held', function (event) {
    var inputs = event.panel ? event.panel.inputs : {};
    say('held ' + event.attempt + ' ' + event.command + ' ' + inputsText(inputs));
    lastExtrude('last extrude');
    if (inputs.operation !== 'cut') {
      document.getElementById('ask').textContent = 'Choose Cut as the Operation, then click OK.';
      say('asks for Cut');
    }
  });
  mitcad.on('commit_hold_cleared', function (event) {
    distanceSeen = false;
    released = false;
    say('hold cleared ' + event.reason);
  });
  mitcad.on('step_done', function (event) {
    say('done ' + event.step);
    lastExtrude('made');
  });
  mitcad.on('step_left', function (event) { say('left ' + event.step + ' ' + event.reason); });
  document.getElementById('cut').onclick = function () {
    mitcad.startStep(step).then(function (state) { say('started cut ' + state.step.target.panel_button); },
                                function (error) { say('refused: ' + error.message); });
    return false;
  };
  setInterval(poll, 400);
  say('page ready');
}
</script>
</body></html>
"""


def prepare_hold_commit(directory):
    """The held OK's runs (mitcad#3862): a tutorials repository of the
    test's own with the held OK's tutorial (HOLD_COMMIT_PAGE), a bare clone
    of it as the source, and each layout's folder with its driver's steps
    (<layout>/<layout>.mitcad-ui), after what an earlier run left is
    removed."""
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    for name in ["course", "source.git"] + list(HOLD_COMMIT_LAYOUTS):
        remove(directory / name)
    course = directory / "course"
    tutorial = course / "tutorials" / HOLD_COMMIT_TUTORIAL
    tutorial.mkdir(parents=True)
    (course / "mitcad-tutorials.json").write_text(json.dumps(
        {"format": "mitcad-tutorials", "version": 1, "name": "Held OK tutorials"}), encoding="utf-8")
    (tutorial / "tutorial.json").write_text(json.dumps(
        {"id": HOLD_COMMIT_TUTORIAL, "title": "Held OK", "language": "en", "version": "1.0",
         "min_mitcad": "0.1.0", "license": "CC0-1.0", "description": "A cut checked before its OK.",
         "start": "index.html"}), encoding="utf-8")
    (tutorial / "index.html").write_text(HOLD_COMMIT_PAGE, encoding="utf-8")
    git(course, "init", "-q")
    git(course, "add", "-A")
    git(course, "commit", "-q", "-m", "Held OK")
    source = directory / "source.git"
    git(directory, "clone", "-q", "--bare", str(course), str(source))
    for layout in HOLD_COMMIT_LAYOUTS:
        (directory / layout).mkdir()
        (directory / layout / (layout + ".mitcad-ui")).write_text(hold_commit_workflow(source.as_posix()),
                                                                   encoding="utf-8")
    return directory


def hold_commit_workflow(source):
    """The driver's steps of a held OK run (mitcad#3862): the test's
    tutorial started from its card; in its design a 40 x 30 x 20 mm block
    (Sketch1 F1, Extrude1 F2) and a 10 x 10 mm rectangle sketched under it
    (Sketch2 F3), which Extrude takes, so that Join and Cut are both valid.
    The page's step on the panel's OK, with holdCommit: Enter with the panel
    as it opened is held, Esc clears the hold and the step stays; in a new
    panel the page reads Distance 30 mm (the automatic Operation turns to
    Cut), then Operation Join chosen by hand and Extent All; Enter while
    that preview computes and OK after it are held, nothing
    made; the window resized; Cut: the page releases the hold, which makes
    nothing; OK makes one cut through all and completes the step."""
    block = {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30}
    base = {"cmd": "add_feature", "def": {
        "type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
        "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}
    hole = {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [15, 10], "width": 10, "height": 10}
    lines = [
        "wait-idle",
        "set-setting tutorials/sources '%s'" % json.dumps([source]),
        "mark",
        "command help.tutorials",
        "expect-log '^Start page section: tutorials$' 20",
        "expect-log '^Library fetched: tutorials Held OK tutorials \\(\\) from ' 60",
        "expect-log '^Tutorials: listed %s \\(Held OK\\) from .*: not started$' 30" % HOLD_COMMIT_TUTORIAL,
        "wait-idle",
        "mark",
        "button '^Start$' tutorialStart_%s" % HOLD_COMMIT_TUTORIAL,
        "expect-log '^Tutorial: opened Held OK ' 30",
        "focus-main",
        "expect-log '^Tutorial page loaded: file:.*/%s/index\\.html \\(bridge: yes\\)$' 90" % HOLD_COMMIT_TUTORIAL,
        "expect-log '^Tutorial page says: page ready$' 30",
        "expect-log '^Tutorial page says: panel none$' 30",
        "window-resize 1280 800",
        "wait-idle",
        # The block and the rectangle under it, in the tutorial's own design.
        "mark",
        "model-command '{\"cmd\":\"sketch.create\"}'",
        "model-command '%s'" % json.dumps(block),
        "model-command '%s'" % json.dumps(base),
        "model-command '{\"cmd\":\"sketch.create\"}'",
        "model-command '%s'" % json.dumps(hole),
        "wait-idle",
        "mark",
        "command solid.extrude",
        "expect-log '^Command Extrude started' 10",
        "wait-log '^Extrude Profiles: 1 profile' 20",
        "wait-log '^Panel Extrude OK at ' 20",
        "wait-idle",
        "expect-log '^Tutorial page says: panel solid\\.extrude distance=' 20",
        # 1. The page's step on OK, holding it.
        "mark",
        "invoke-widget tutorialPage clickLink 'Start the Cut step'",
        "expect-log '^Guide: step cut started: target the panel.s OK, navigation free$' 30",
        "expect-log '^Tutorial page says: started cut ok$' 20",
        "expect-log '^Guide: step cut target at -?[0-9]+,-?[0-9]+ [0-9]+x[0-9]+$' 10",
        "wait-idle",
        "capture-undo-depth before",
        # Enter with the panel as it opened: held; Esc clears the hold, the
        # step stays.
        "mark",
        "focus-main",
        "key Return",
        "expect-log '^Guide: step cut OK of solid\\.extrude held \\(attempt 1\\)$' 20",
        "expect-log '^Tutorial page says: held 1 solid\\.extrude ' 20",
        "expect-log '^Tutorial page says: asks for Cut$' 20",
        "expect-log '^Tutorial page says: last extrude F2 new_body distance$' 20",
        "wait-idle",
        "expect-no-log '^Added extrude '",
        "mark",
        "focus-main",
        "key Escape",
        "expect-log '^Command Extrude cancelled' 20",
        "expect-log '^Guide: step cut OK hold cleared \\(cancel\\)$' 20",
        "expect-log '^Tutorial page says: hold cleared cancel$' 20",
        "expect-log '^Tutorial page says: panel none$' 20",
        "wait-idle",
        "expect-no-log '^Guide: step cut (left|done)'",
        "expect-undo-depth ${before} 0",
        # 2. A new panel, held again: Distance 30 mm read while Extent is
        # Distance.
        "mark",
        "command solid.extrude",
        "expect-log '^Command Extrude started' 10",
        "wait-log '^Panel Extrude input distance at ' 20",
        "wait-idle",
        "type-in '^Panel Extrude input distance at ' '30'",
        "wait-idle",
        "expect-log '^Tutorial page says: panel solid\\.extrude distance=30 mm extent=distance ' 20",
        "expect-log '^Tutorial page says: distance checked$' 20",
        # Operation Join chosen by hand (the automatic choice, Cut for a
        # tool going into the block, stays off for the rest of the
        # command), then Extent All, which hides Distance.
        "mark",
        "qt-choice input_operation 'Join'",
        "wait-idle",
        "expect-log '^Extrude: operation chosen by hand' 20",
        "expect-log '^Tutorial page says: panel solid\\.extrude distance=30 mm extent=distance operation=join$' 20",
        "mark",
        "qt-choice input_extent 'All'",
        # Enter at once after the choice, its preview perhaps still
        # computing: held, and the page hears of it with Join.
        "focus-main",
        "key-now Return",
        "expect-log '^Guide: step cut OK of solid\\.extrude held \\(attempt 2\\)$' 20",
        "wait-idle",
        "expect-log '^Tutorial page says: held 2 solid\\.extrude distance=hidden extent=through_all "
        "operation=join$' 20",
        "expect-log '^Tutorial page says: panel solid\\.extrude distance=hidden extent=through_all "
        "operation=join$' 20",
        # OK clicked once the preview is shown: held, the design as it was.
        "mark",
        "button '^OK$' commandOk",
        "expect-log '^Guide: step cut OK of solid\\.extrude held \\(attempt 3\\)$' 20",
        "expect-log '^Tutorial page says: held 3 solid\\.extrude distance=hidden extent=through_all "
        "operation=join$' 20",
        "expect-log '^Tutorial page says: asks for Cut$' 20",
        "expect-log '^Tutorial page says: last extrude F2 new_body distance$' 20",
        "wait-idle",
        "expect-no-log '^Added extrude '",
        "expect-no-log '^Guide: step cut (left|done)'",
        "expect-undo-depth ${before} 0",
        # 3. The window resized: the outline follows OK (the wrapper checks
        # its last place against OK's and the callout's).
        "mark",
        "window-resize 1100 700",
        "wait-idle",
        "expect-log '^Guide: step cut target at -?[0-9]+,-?[0-9]+ [0-9]+x[0-9]+$' 10",
        "sleep 600",
        # 4. Cut: the page sees all three as the step asks and releases the
        # hold; the release alone makes nothing.
        "mark",
        "qt-choice input_operation 'Cut'",
        "wait-idle",
        "expect-log '^Tutorial page says: panel solid\\.extrude distance=hidden extent=through_all "
        "operation=cut$' 20",
        "expect-log '^Guide: step cut OK released \\(released\\)$' 20",
        "expect-log '^Tutorial page says: released released$' 20",
        "sleep 1000",
        "wait-idle",
        "expect-no-log '^Added extrude '",
        "expect-no-log '^Guide: step cut (left|done)'",
        "expect-undo-depth ${before} 0",
        # A fresh OK: one cut through all, the step done.
        "mark",
        "button '^OK$' commandOk",
        "expect-log '^Added extrude \\(Cut\\), distance all$' 30",
        "expect-log '^Guide: step cut done: command solid\\.extrude finished$' 20",
        "expect-log '^Tutorial page says: done cut$' 20",
        "expect-log '^Tutorial page says: made F[0-9]+ cut through_all$' 20",
        "capture cut '^Tutorial page says: made (F[0-9]+) cut through_all$'",
        "wait-idle",
        "expect-no-log '^Guide: step cut OK of '",
        "expect-undo-depth ${before} 1",
        "expect-model-text '{\"query\":\"feature\",\"uid\":\"${cut}\"}' 'def.operation' '^cut$'",
        "expect-model-text '{\"query\":\"feature\",\"uid\":\"${cut}\"}' 'def.extent.type' '^through_all$'",
        "mark",
        "command help.leave_tutorial",
        "expect-log '^Tutorial: pane closed$' 20",
        "wait-idle",
        "quit",
    ]
    return "\n".join(lines) + "\n"


def last_place(lines, prefix):
    """The last line of `lines` starting with `prefix` ("... at x,y" or "...
    at x,y wxh"), as (x, y, width, height); width and height 0 for a point;
    None when there is none."""
    found = None
    for line in lines:
        if line.startswith(prefix):
            words = line.split()
            if "x" in words[-1] and "," in words[-2]:
                x, y = words[-2].split(",")
                width, height = words[-1].split("x")
                found = (int(x), int(y), int(width), int(height))
            elif "," in words[-1]:
                x, y = words[-1].split(",")
                found = (int(x), int(y), 0, 0)
    return found


def check_hold_commit_places(text, layout, log_path):
    """The step's last outline before it was done holds OK's last logged
    place, and its last callout does not overlap the outline (mitcad#3862):
    after the window was resized, the learner reaches OK without moving the
    callout."""
    lines = text.splitlines()
    done = next((i for i, line in enumerate(lines) if line.startswith("Guide: step cut done:")), len(lines))
    before = lines[:done]
    outline = last_place(before, "Guide: step cut outline at ")
    ok = last_place(before, "Panel Extrude OK at ")
    callout = last_place(before, "Guide: step cut callout at ")
    if outline is None or ok is None or callout is None:
        raise RuntimeError("%s: no outline, OK place or callout logged (%s, %s, %s): %s"
                           % (layout, outline, ok, callout, log_path))
    ox, oy, ow, oh = outline
    if not (ox <= ok[0] <= ox + ow and oy <= ok[1] <= oy + oh):
        raise RuntimeError("%s: OK at %d,%d is not in the outline %s: %s" % (layout, ok[0], ok[1], outline, log_path))
    cx, cy, cw, ch = callout
    apart = cx + cw <= ox or ox + ow <= cx or cy + ch <= oy or oy + oh <= cy
    if not apart:
        raise RuntimeError("%s: the callout %s covers the outline on OK %s: %s" % (layout, callout, outline, log_path))
    print("ok   %s: OK at %d,%d in its outline %s, the callout %s clear of it" % (layout, ok[0], ok[1], outline,
                                                                                callout))


def run_hold_commit(app, cli, directory, qt_bin=None, component=None):
    """A step that holds the panel's OK (mitcad#3862) until its page has
    checked the panel, in the Floating and the Docked layout, each in a run
    of its own."""
    del cli  # the same arguments as the other UI tests; nothing to build here
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    with local_files(directory, "hold-commit") as files:
        prepare_hold_commit(files)
        for layout in HOLD_COMMIT_LAYOUTS:
            beside_log(files / layout / (layout + ".mitcad-ui"), directory)
            text = run_app(app, directory, layout, qt_bin, component, arguments=("--chrome=" + layout,),
                           files=files / layout)
            check_hold_commit_places(text, layout, directory / (layout + ".log"))
    print("PASS: Tutorial with a held OK: the page reads Extrude's Distance, Extent and Operation before OK, OK "
          "and Enter with Join held without a change to the design or its undo history, Esc clears the hold, the "
          "outline on OK and the callout apart after a resize, the page's release alone makes nothing and the "
          "next OK makes one cut through all, in the Floating and the Docked layout")


# A tutorial replaced or left while its page is being made (mitcad#5139,
# MitCad Cloud feedback report 1977): two tutorials of the test's own, each
# a page that says it is ready.
REOPEN_TUTORIALS = {"first": "First page", "second": "Second page"}
REOPEN_PAGE = """<!doctype html>
<html><head><meta charset="utf-8"><title>%(title)s</title></head><body>
<h1>%(title)s</h1>
<script>
console.log('mitcad:tutorial:ready %(id)s' + (window.mitcad ? '' : ' without the bridge'));
</script>
</body></html>
"""
# The engine's line as a closed tutorial page's private request context is
# let go (CefEngine.cpp, releaseTutorialContext).
REOPEN_RELEASED = "Component browser: a closed tutorial page's context released ("


def reopen_workflow(source):
    """The test driver's steps of the reopen run (mitcad#5139): the first
    tutorial started and, at once, while its browser is being made and its
    page loads, the second one started over it (the first one's view goes);
    the second one's page loaded and left; the first one started again and
    left at once. Each closed tutorial's private context is let go, at the
    latest after its time limit, before the next step."""
    released = "'^Component browser: a closed tutorial page.s context released \\(' 30"
    lines = [
        "wait-idle",
        "set-setting tutorials/sources '%s'" % json.dumps([source]),
        "mark",
        "command help.tutorials",
        "expect-log '^Start page section: tutorials$' 20",
        "expect-log '^Library fetched: tutorials Reopen tutorials \\(\\) from ' 60",
        "expect-log '^Tutorials: listed first \\(First page\\) from .*: not started$' 30",
        "expect-log '^Tutorials: listed second \\(Second page\\) from .*: not started$' 30",
        "wait-idle",
        # 1. The first one, replaced by the second one while it loads.
        "mark",
        "button '^Start$' tutorialStart_first",
        "expect-log '^Tutorials: chosen first \\(start\\)$' 20",
        "expect-log '^Tutorial: opened First page ' 30",
        "mark",
        "command help.tutorials",
        "expect-log '^Start page section: tutorials$' 20",
        "expect-log '^Tutorials: listed second \\(Second page\\) from .*: not started$' 30",
        "button '^Start$' tutorialStart_second",
        "expect-log '^Tutorials: chosen second \\(start\\)$' 20",
        "expect-log '^Tutorial: opened Second page ' 30",
        "focus-main",
        "expect-log '^Tutorial page loaded: file:.*/second/index\\.html \\(bridge: yes\\)$' 90",
        "expect-log '^Tutorial page says: ready second$' 30",
        # The first one's browser closed (made after its view went, or
        # closed by it) and its context let go.
        "expect-ever " + released,
        # 2. The second one left with its page shown.
        "mark",
        "command help.leave_tutorial",
        "expect-log '^Tutorial: pane closed$' 20",
        "expect-log " + released,
        # 3. The first one again, left at once while its browser is made.
        "mark",
        "command help.tutorials",
        "expect-log '^Start page section: tutorials$' 20",
        "expect-log '^Tutorials: listed first \\(First page\\) from .*: ' 30",
        "button '^(Start|Continue)$' tutorialStart_first",
        "expect-log '^Tutorial: opened First page ' 30",
        "command help.leave_tutorial",
        "expect-log '^Tutorial: pane closed$' 20",
        "expect-log " + released,
        "wait-idle",
        "quit",
    ]
    return "\n".join(lines) + "\n"


def prepare_reopen(directory):
    """The reopen run's tutorials repository (a bare clone, the source) and
    the test driver's steps (reopen.mitcad-ui), after what an earlier run
    left is removed."""
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    for name in ("course", "source.git", "cache", "installed", "profile", "components", "reopen.mitcad-ui",
                 "reopen.log"):
        remove(directory / name)
    for left in directory.glob("settings-*"):
        remove(left)
    course = directory / "course"
    (course / "tutorials").mkdir(parents=True)
    (course / "mitcad-tutorials.json").write_text(json.dumps(
        {"format": "mitcad-tutorials", "version": 1, "name": "Reopen tutorials"}), encoding="utf-8")
    for order, (identifier, title) in enumerate(REOPEN_TUTORIALS.items(), start=1):
        tutorial = course / "tutorials" / identifier
        tutorial.mkdir()
        (tutorial / "tutorial.json").write_text(json.dumps(
            {"id": identifier, "title": title, "language": "en", "version": "1.0", "min_mitcad": "0.1.0",
             "license": "CC0-1.0", "description": "A page that says it is ready.", "start": "index.html",
             "order": order}), encoding="utf-8")
        (tutorial / "index.html").write_text(REOPEN_PAGE % {"id": identifier, "title": title}, encoding="utf-8")
    git(course, "init", "-q")
    git(course, "add", "-A")
    git(course, "commit", "-q", "-m", "Reopen tutorials")
    source = directory / "source.git"
    git(directory, "clone", "-q", "--bare", str(course), str(source))
    (directory / "reopen.mitcad-ui").write_text(reopen_workflow(source.as_posix()), encoding="utf-8")
    return directory


def run_reopen(app, cli, directory, qt_bin=None, component=None, example=None):
    """A tutorial replaced by another while its page loads, one left with
    its page shown and one left while its browser is made (mitcad#5139):
    the run ends with exit code 0 and no fatal check of the browser
    component (run_app), each of the three tutorial pages' private contexts
    is let go once, and CEF ends with no browser left open or being made."""
    del cli, example  # the same arguments as the other UI tests; nothing to build here
    directory = prepare_reopen(directory)
    text = run_app(app, directory, "reopen", qt_bin, component)
    log_path = directory / "reopen.log"
    released = [line for line in text.splitlines() if REOPEN_RELEASED in line]
    if len(released) != len(REOPEN_TUTORIALS) + 1:
        raise RuntimeError("%d closed tutorial pages' contexts were let go, not 3: %s" % (len(released), log_path))
    for left in ("did not close before CEF ended", "were still being made when CEF ended",
                 "did not finish closing"):
        if left in text:
            raise RuntimeError("CEF ended with a browser or a context left (%s): %s" % (left, log_path))
    if "Component browser: CEF ended" not in text:
        raise RuntimeError("CEF did not end at the quit: %s" % log_path)
    print("PASS: Tutorials replaced and left while loading: a tutorial replaced by another as its page loads, "
          "one left with its page shown and one left at once; each private context let go once, CEF ended "
          "with no browser left, exit code 0, no fatal check")


# The installed-scopes runs (mitcad#3504, follow-up of mitcad#3346): this
# build's installer installs MitCad silently in each of its scopes, in the
# installer's own folders (just for the current user:
# %LOCALAPPDATA%\Programs\Mitcad; for all users: Program Files\Mitcad), and
# the installed mitcad.exe is started as each launch route starts it that
# can be started without a desktop: as the installer's last page runs it
# (its Run, in the installation's folder) and from the Start menu shortcut
# the installation made (its target, arguments and working folder). The
# elevated installer's start through the shell (explorer.exe) needs a desktop
# session; the tests' session has none. Each run is without administrator
# rights (run_unelevated), as a person's is by every route (the installer just
# for the current user runs as the user, the elevated one starts MitCad
# through the shell as the user, the shortcut is the shell's), also where the
# tests' session is elevated; the installer just for the current user runs so
# too (mitcad#3504, second round). The third run of a scope is the first
# start after an installation, where the refusal was reported (third round):
# started as the last page starts it, with no web browser component
# installed, which is downloaded as the tutorial is started, and the
# tutorial opened right after.
INSTALLED_SCOPES = ("user", "all")
INSTALLED_SCOPE_WORDS = {"user": "just for the current user", "all": "for all users"}
INSTALLED_ROUTES = ("installer", "shortcut")
INSTALLED_DOWNLOAD = "download"
# The version of the package the test serves: a release's form, which the
# build's own ("0.0.0-build") is not told apart from in a log.
SERVED_COMPONENT_VERSION = "2026.101.1"
# Mesa's software OpenGL beside the installed copy (a VM has no GPU), as
# tools/installer-windows-test.ps1 does.
MESA_DLLS = ("opengl32.dll", "libgallium_wgl.dll")
# The exit code ctest takes for skipped (SKIP_RETURN_CODE).
SKIPPED = 77


def update_test_hooks(build):
    """Whether the build reads the tests' update variables (the CMake
    option MITCAD_UPDATE_TEST_HOOKS, docs/updates.md "The test hooks"); a
    release's does not."""
    cache = Path(build) / "CMakeCache.txt"
    try:
        text = cache.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return False
    return re.search(r"^MITCAD_UPDATE_TEST_HOOKS:BOOL=(ON|1|TRUE|YES|Y)\s*$", text, re.MULTILINE) is not None


def find_openssl():
    """openssl of the PATH or of Git for Windows (as
    tools/installer-windows-test.ps1 finds it), or None."""
    found = shutil.which("openssl")
    if found:
        return found
    git_folder = Path(os.environ.get("ProgramFiles", r"C:\Program Files")) / "Git"
    for name in ("mingw64/bin/openssl.exe", "usr/bin/openssl.exe"):
        if (git_folder / name).is_file():
            return str(git_folder / name)
    return None


def package_component(component, package):
    """The built web browser component's folder as a release's package (a
    zip with component.json at its top) of SERVED_COMPONENT_VERSION; its
    component.json's content."""
    component = Path(component)
    described = json.loads((component / "component.json").read_text(encoding="utf-8"))
    described["version"] = SERVED_COMPONENT_VERSION
    with zipfile.ZipFile(package, "w", zipfile.ZIP_DEFLATED, compresslevel=1) as archive:
        archive.writestr("component.json", json.dumps(described))
        for path in sorted(component.rglob("*")):
            name = path.relative_to(component).as_posix()
            if path.is_file() and name != "component.json":
                archive.write(path, name)
    return described


@contextlib.contextmanager
def served_component(build, component, directory):
    """The built component served as a release serves it (mitcad#3504): its
    package and an update manifest signed with a key made for this run, on
    a local HTTPS server (update-test-server.py) with a certificate made for
    it. Gives the environment that has a test build of MitCad download it;
    the server is ended and the package removed after."""
    tool = next((path for path in (Path(build) / "mitcad-release.exe", Path(build) / "core" / "mitcad-release.exe")
                 if path.is_file()), None)
    openssl = find_openssl()
    if tool is None or openssl is None:
        raise RuntimeError("the download needs openssl and the build's mitcad-release (%s, %s)" % (openssl, tool))
    www = directory / "www"
    www.mkdir(parents=True)
    certificate, key, port_file = directory / "cert.pem", directory / "key.pem", directory / "port"
    with (directory / "server.log").open("ab") as log:
        subprocess.run([openssl, "req", "-x509", "-newkey", "ec", "-pkeyopt", "ec_paramgen_curve:prime256v1",
                        "-nodes", "-days", "2", "-subj", "/CN=localhost",
                        "-addext", "subjectAltName=IP:127.0.0.1,DNS:localhost",
                        "-keyout", str(key), "-out", str(certificate)],
                       stdout=log, stderr=subprocess.STDOUT, check=True, timeout=60)
        package = www / "component.zip"
        described = package_component(component, package)
        server = subprocess.Popen([sys.executable, str(Path(__file__).resolve().parent / "update-test-server.py"),
                                   str(www), str(certificate), str(key), str(directory / "requests.log"),
                                   str(port_file)], stdout=log, stderr=subprocess.STDOUT)
        try:
            limit = time.monotonic() + 30
            while not port_file.is_file():
                if server.poll() is not None or time.monotonic() > limit:
                    raise RuntimeError("the HTTPS server did not start: %s" % (directory / "server.log"))
                time.sleep(0.1)
            base = "https://127.0.0.1:%s" % port_file.read_text(encoding="ascii").strip()
            signing = dict(os.environ, MITCAD_RELEASE_KEY=secrets.token_hex(32))
            signing.pop("MITCAD_RELEASE_KEY_FILE", None)
            public = subprocess.run([str(tool), "public-key"], env=signing, capture_output=True, text=True,
                                    check=True, timeout=60).stdout.strip()
            subprocess.run([str(tool), "manifest", "--version", "0.0.1", "--notes", base + "/notes.html",
                            "--browser", described["platform"], str(described["abi"]), SERVED_COMPONENT_VERSION,
                            described["cef"], "0" * 64, str(package), base + "/component.zip",
                            "--out", str(www / "update-manifest.json")],
                           env=signing, stdout=log, stderr=subprocess.STDOUT, check=True, timeout=120)
            yield {"MITCAD_UPDATE_URL": base + "/update-manifest.json", "MITCAD_UPDATE_TEST_KEY": public,
                   "MITCAD_UPDATE_TEST_CA": str(certificate),
                   # Not the build's component, which is never downloaded.
                   "MITCAD_BROWSER_COMPONENT_DIR": ""}
        finally:
            server.terminate()
            server.wait(timeout=30)
            remove(www)


def installed_workflow(source, manifest, download=False):
    """The reported runs' steps: the example's tutorial started from its
    card (with `download` its web browser component downloaded first) and
    done to its end, Back to Tutorials and Start Again (the tutorial
    started again after the first was left), left; then Component from Web
    opened in the same run (the same browser)."""
    lines = (["wait-idle"] + example_open(source, manifest, download=download) + example_first_step()
             + example_sketch_steps() + example_extrude_steps() + example_back_and_again(manifest))
    lines += [
        "mark",
        "command help.leave_tutorial",
        "expect-log '^Tutorial: pane closed$' 20",
        "wait-idle",
        "mark",
        "command insert.component_web",
        "focus-dialog '^Component from Web$' 30",
        "expect-log '^Component browser opened: [0-9]+ site\\(s\\)$' 30",
        "expect-log '^Component browser load end data:' 60",
        "focus-main",
        "quit",
    ]
    return "\n".join(lines) + "\n"


def newest_installer(build):
    """This build's installer (mitcad-*-windows-x64.exe, the newest), or
    None."""
    found = sorted(Path(build).glob("mitcad-*-windows-x64.exe"), key=lambda path: path.stat().st_mtime)
    return found[-1] if found else None


def is_administrator():
    import ctypes  # Windows only
    try:
        return bool(ctypes.windll.shell32.IsUserAnAdmin())
    except (AttributeError, OSError):
        return False


def unelevated_token():
    """This process's user without administrator rights (mitcad#3504), as a
    person's own start is: Safer's normal user level of this process's token
    (the Administrators group for deny only, no administrator privileges)
    at medium integrity, as a primary token for CreateProcessAsUserW. A
    restricted copy of the caller's own token needs no privilege to be
    assigned. The token's handle; the caller closes it."""
    import ctypes  # Windows only
    from ctypes import wintypes
    advapi = ctypes.WinDLL("advapi32", use_last_error=True)
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    advapi.SaferCreateLevel.argtypes = [wintypes.DWORD, wintypes.DWORD, wintypes.DWORD,
                                        ctypes.POINTER(wintypes.HANDLE), ctypes.c_void_p]
    advapi.SaferCreateLevel.restype = wintypes.BOOL
    advapi.SaferComputeTokenFromLevel.argtypes = [wintypes.HANDLE, wintypes.HANDLE, ctypes.POINTER(wintypes.HANDLE),
                                                  wintypes.DWORD, ctypes.c_void_p]
    advapi.SaferComputeTokenFromLevel.restype = wintypes.BOOL
    advapi.SaferCloseLevel.argtypes = [wintypes.HANDLE]
    advapi.SaferCloseLevel.restype = wintypes.BOOL
    advapi.ConvertStringSidToSidW.argtypes = [wintypes.LPCWSTR, ctypes.POINTER(ctypes.c_void_p)]
    advapi.ConvertStringSidToSidW.restype = wintypes.BOOL
    advapi.GetLengthSid.argtypes = [ctypes.c_void_p]
    advapi.GetLengthSid.restype = wintypes.DWORD
    advapi.SetTokenInformation.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD]
    advapi.SetTokenInformation.restype = wintypes.BOOL
    kernel.LocalFree.argtypes = [ctypes.c_void_p]
    kernel.LocalFree.restype = ctypes.c_void_p
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel.CloseHandle.restype = wintypes.BOOL

    def failed(what):
        error = ctypes.get_last_error()
        return OSError(error, "%s failed (error %d)" % (what, error))

    # SAFER_SCOPEID_USER, SAFER_LEVELID_NORMALUSER, SAFER_LEVEL_OPEN.
    level = wintypes.HANDLE()
    if not advapi.SaferCreateLevel(2, 0x20000, 1, ctypes.byref(level), None):
        raise failed("SaferCreateLevel")
    token = wintypes.HANDLE()
    try:
        if not advapi.SaferComputeTokenFromLevel(level, None, ctypes.byref(token), 0, None):
            raise failed("SaferComputeTokenFromLevel")
    finally:
        advapi.SaferCloseLevel(level)

    class SidAndAttributes(ctypes.Structure):
        _fields_ = [("sid", ctypes.c_void_p), ("attributes", wintypes.DWORD)]

    # The medium integrity label (S-1-16-8192, SE_GROUP_INTEGRITY) as
    # TokenIntegrityLevel (25): Safer keeps the caller's high one.
    sid = ctypes.c_void_p()
    if not advapi.ConvertStringSidToSidW("S-1-16-8192", ctypes.byref(sid)):
        error = failed("ConvertStringSidToSidW")
        kernel.CloseHandle(token)
        raise error
    try:
        label = SidAndAttributes(sid, 0x20)
        if not advapi.SetTokenInformation(token, 25, ctypes.byref(label),
                                          ctypes.sizeof(label) + advapi.GetLengthSid(sid)):
            error = failed("SetTokenInformation (medium integrity)")
            kernel.CloseHandle(token)
            raise error
    finally:
        kernel.LocalFree(sid)
    return token


def integrity_of(process):
    """The integrity level of a started process (its handle), as the last
    part of its label: 8192 medium, as a person's program has, 12288 high,
    an administrator's."""
    import ctypes  # Windows only
    from ctypes import wintypes
    advapi = ctypes.WinDLL("advapi32", use_last_error=True)
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    advapi.OpenProcessToken.argtypes = [wintypes.HANDLE, wintypes.DWORD, ctypes.POINTER(wintypes.HANDLE)]
    advapi.OpenProcessToken.restype = wintypes.BOOL
    advapi.GetTokenInformation.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p, wintypes.DWORD,
                                           ctypes.POINTER(wintypes.DWORD)]
    advapi.GetTokenInformation.restype = wintypes.BOOL
    advapi.GetSidSubAuthorityCount.argtypes = [ctypes.c_void_p]
    advapi.GetSidSubAuthorityCount.restype = ctypes.POINTER(ctypes.c_ubyte)
    advapi.GetSidSubAuthority.argtypes = [ctypes.c_void_p, wintypes.DWORD]
    advapi.GetSidSubAuthority.restype = ctypes.POINTER(wintypes.DWORD)
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    token = wintypes.HANDLE()
    # TOKEN_QUERY
    if not advapi.OpenProcessToken(process, 8, ctypes.byref(token)):
        raise OSError(ctypes.get_last_error(), "the started process's token could not be opened")
    try:
        # TokenIntegrityLevel (25): a SID_AND_ATTRIBUTES, then its SID.
        label = ctypes.create_string_buffer(256)
        size = wintypes.DWORD()
        if not advapi.GetTokenInformation(token, 25, label, len(label), ctypes.byref(size)):
            raise OSError(ctypes.get_last_error(), "the started process's integrity level could not be read")
        sid = ctypes.cast(label, ctypes.POINTER(ctypes.c_void_p))[0]
        last = advapi.GetSidSubAuthorityCount(sid)[0] - 1
        return advapi.GetSidSubAuthority(sid, last)[0]
    finally:
        kernel.CloseHandle(token)


def run_unelevated(command, environment, cwd, log, timeout):
    """`command` (a list) with the variables of `environment` in the
    working folder `cwd` (this process's when None), as this process's user
    without administrator rights (unelevated_token; mitcad#3504), its
    output and errors into the open file `log`, waited for at most
    `timeout` seconds (then ended, and subprocess.TimeoutExpired). Its exit
    code."""
    import ctypes  # Windows only
    from ctypes import wintypes
    import msvcrt  # Windows only
    kernel = ctypes.WinDLL("kernel32", use_last_error=True)
    advapi = ctypes.WinDLL("advapi32", use_last_error=True)

    class StartupInfo(ctypes.Structure):
        _fields_ = [("cb", wintypes.DWORD), ("reserved", wintypes.LPWSTR), ("desktop", wintypes.LPWSTR),
                    ("title", wintypes.LPWSTR), ("x", wintypes.DWORD), ("y", wintypes.DWORD),
                    ("x_size", wintypes.DWORD), ("y_size", wintypes.DWORD), ("x_chars", wintypes.DWORD),
                    ("y_chars", wintypes.DWORD), ("fill", wintypes.DWORD), ("flags", wintypes.DWORD),
                    ("show", wintypes.WORD), ("reserved2_size", wintypes.WORD), ("reserved2", ctypes.c_void_p),
                    ("input", wintypes.HANDLE), ("output", wintypes.HANDLE), ("error", wintypes.HANDLE)]

    class ProcessInformation(ctypes.Structure):
        _fields_ = [("process", wintypes.HANDLE), ("thread", wintypes.HANDLE), ("process_id", wintypes.DWORD),
                    ("thread_id", wintypes.DWORD)]

    advapi.CreateProcessAsUserW.argtypes = [wintypes.HANDLE, wintypes.LPCWSTR, ctypes.c_void_p, ctypes.c_void_p,
                                            ctypes.c_void_p, wintypes.BOOL, wintypes.DWORD, ctypes.c_void_p,
                                            wintypes.LPCWSTR, ctypes.POINTER(StartupInfo),
                                            ctypes.POINTER(ProcessInformation)]
    advapi.CreateProcessAsUserW.restype = wintypes.BOOL
    kernel.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
    kernel.WaitForSingleObject.restype = wintypes.DWORD
    kernel.GetExitCodeProcess.argtypes = [wintypes.HANDLE, ctypes.POINTER(wintypes.DWORD)]
    kernel.GetExitCodeProcess.restype = wintypes.BOOL
    kernel.TerminateProcess.argtypes = [wintypes.HANDLE, wintypes.UINT]
    kernel.TerminateProcess.restype = wintypes.BOOL
    kernel.CloseHandle.argtypes = [wintypes.HANDLE]
    kernel.CloseHandle.restype = wintypes.BOOL

    log.flush()
    output = msvcrt.get_osfhandle(log.fileno())
    line = subprocess.list2cmdline([str(part) for part in command])
    command_line = ctypes.create_unicode_buffer(line, len(line) + 1)
    # CREATE_UNICODE_ENVIRONMENT's block: NAME=value\0 ... \0, sorted by
    # name regardless of case as CreateProcess wants it.
    block = "".join("%s=%s\0" % (name, value)
                    for name, value in sorted(environment.items(), key=lambda item: item[0].upper())) + "\0"
    environment_block = (ctypes.c_wchar * len(block))(*block)
    startup = StartupInfo()
    startup.cb = ctypes.sizeof(StartupInfo)
    startup.flags = 0x100  # STARTF_USESTDHANDLES
    startup.output = output
    startup.error = output
    information = ProcessInformation()
    token = unelevated_token()
    os.set_handle_inheritable(output, True)
    try:
        if not advapi.CreateProcessAsUserW(token, None, command_line, None, None, True, 0x400, environment_block,
                                           None if cwd is None else str(cwd), ctypes.byref(startup),
                                           ctypes.byref(information)):
            error = ctypes.get_last_error()
            raise OSError(error, "%s could not be started without administrator rights (error %d)"
                          % (command[0], error))
    finally:
        os.set_handle_inheritable(output, False)
        kernel.CloseHandle(token)
    try:
        kernel.CloseHandle(information.thread)
        integrity = integrity_of(information.process)
        if integrity > 8192:
            kernel.TerminateProcess(information.process, 1)
            raise RuntimeError("%s was started with administrator rights (integrity level %d)"
                               % (command[0], integrity))
        # WAIT_TIMEOUT
        if kernel.WaitForSingleObject(information.process, int(timeout * 1000)) == 0x102:
            kernel.TerminateProcess(information.process, 1)
            kernel.WaitForSingleObject(information.process, 30000)
            raise subprocess.TimeoutExpired(command, timeout)
        code = wintypes.DWORD()
        if not kernel.GetExitCodeProcess(information.process, ctypes.byref(code)):
            error = ctypes.get_last_error()
            raise OSError(error, "the exit code of %s could not be read (error %d)" % (command[0], error))
        return code.value
    finally:
        kernel.CloseHandle(information.process)


# The lines of a run's log that say how Windows' version was read and where
# the run was (BrowserWindowsVersion.cpp, mitcad#3346 and mitcad#3504), and
# the refusal when there was one.
VERSION_LINE = re.compile(r"Component browser: (Windows' version .*|not started: .*|run: .*)"
                          r"|.*: the web browser is not started \(.*\)")


def version_lines(log_path):
    """The version read's lines of a run's log (VERSION_LINE), for the test's
    output also when the run failed; empty when there is no log."""
    try:
        text = Path(log_path).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return []
    return [match.group(0).strip() for match in (VERSION_LINE.search(line) for line in text.splitlines())
            if match]


def installed_folder(scope):
    """Where the installation of `scope` is, as its uninstall entry says
    (InstallLocation; the 32-bit installer's view of the registry), or
    None."""
    import winreg  # Windows only
    root = winreg.HKEY_CURRENT_USER if scope == "user" else winreg.HKEY_LOCAL_MACHINE
    try:
        with winreg.OpenKey(root, r"Software\Microsoft\Windows\CurrentVersion\Uninstall\Mitcad", 0,
                            winreg.KEY_READ | winreg.KEY_WOW64_32KEY) as key:
            return Path(winreg.QueryValueEx(key, "InstallLocation")[0])
    except OSError:
        return None


def uninstall(scope, log):
    """The installation of `scope` uninstalled silently where there is one
    (the test's Mesa copy first: the uninstaller does not know it)."""
    install = installed_folder(scope)
    if install is None or not (install / "Uninstall.exe").is_file():
        return
    for name in MESA_DLLS:
        if (install / "bin" / name).exists():
            remove(install / "bin" / name)
    # NSIS copies the uninstaller elsewhere unless _?= says where the
    # installation is.
    result = subprocess.run([str(install / "Uninstall.exe"), "/S", "_?=" + str(install)], stdout=log,
                            stderr=subprocess.STDOUT, timeout=600)
    if result.returncode:
        raise RuntimeError("the uninstaller of the installation %s ended with exit code %d"
                           % (INSTALLED_SCOPE_WORDS[scope], result.returncode))


def start_menu_shortcut(scope, program):
    """The Start menu shortcut whose target is `program` (the scope's
    Programs folder): its path, arguments and working folder, read through
    the shell (WScript.Shell)."""
    folder = Path(os.environ["APPDATA"] if scope == "user" else os.environ["ProgramData"]) / \
        "Microsoft" / "Windows" / "Start Menu" / "Programs"
    if "'" in str(folder):
        raise RuntimeError("a quote in the Start menu's folder: %s" % folder)
    # -InputObject: an array also of one shortcut (Windows PowerShell 5.1 has
    # no -AsArray).
    script = ("$shell = New-Object -ComObject WScript.Shell; "
              "$links = @(Get-ChildItem -LiteralPath '%s' -Recurse -Filter *.lnk | ForEach-Object { "
              "$link = $shell.CreateShortcut($_.FullName); "
              "[pscustomobject]@{ path = $_.FullName; target = $link.TargetPath; arguments = $link.Arguments; "
              "folder = $link.WorkingDirectory } }); ConvertTo-Json -Compress -InputObject $links" % folder)
    result = subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-Command", script],
                            capture_output=True, text=True, timeout=120)
    if result.returncode:
        raise RuntimeError("the Start menu's shortcuts could not be read: %s" % result.stderr.strip())
    links = json.loads(result.stdout or "[]")
    if isinstance(links, dict):
        links = [links]
    wanted = os.path.normcase(os.path.abspath(program))
    for link in links:
        if link.get("target") and os.path.normcase(os.path.abspath(link["target"])) == wanted:
            return link
    raise RuntimeError("no Start menu shortcut to %s in %s" % (program, folder))


def installed_run_record(text, log_path, program, folder, components=None):
    """The run's version read and where it ran (mitcad#3346's log lines),
    checked: the version read from a file, Windows 10 or newer, the program
    the installed one and the working folder the route's; no refusal, the
    tutorial opened twice and Component from Web opened; with `components`
    (the run's folder of downloaded components) the browser loaded from the
    one downloaded in this run. The lines, for the test's output."""
    refused = re.search(r"(the web browser is not started \(.*\)|Component browser: not started: .*)", text)
    if refused:
        raise RuntimeError("the web browser was refused: %s (%s)" % (refused.group(1), log_path))
    version = re.search(r"Component browser: Windows' version as Chromium reads it: ([0-9.]+)", text)
    source = re.search(r"Component browser: Windows' version from (.*)", text)
    run = re.search(r"Component browser: run: (.*); program (.*); working folder (.*); elevated (\S+)", text)
    if not version or not source or not run:
        raise RuntimeError("the run's log has no version read or no run line: %s" % log_path)
    if int(version.group(1).split(".")[0]) < 10:
        raise RuntimeError("Windows' version read as %s: %s" % (version.group(1), log_path))
    if os.path.normcase(os.path.abspath(run.group(2).strip())) != os.path.normcase(os.path.abspath(program)):
        raise RuntimeError("the run's program is %s, not the installed %s: %s" % (run.group(2), program, log_path))
    if os.path.normcase(os.path.abspath(run.group(3).strip())) != os.path.normcase(os.path.abspath(folder)):
        raise RuntimeError("the run's working folder is %s, not %s: %s" % (run.group(3), folder, log_path))
    # (Its "elevated" says how the session's token was made, and stays "yes"
    # for a token whose rights were taken away: run_unelevated checks the
    # started process's integrity level instead, mitcad#3504.)
    opened = len(re.findall(r"Tutorial: opened ", text))
    if opened < 2:
        raise RuntimeError("the tutorial opened %d time(s), not twice (Start, then Start Again): %s"
                           % (opened, log_path))
    if "Component browser opened: " not in text:
        raise RuntimeError("Component from Web did not open: %s" % log_path)
    if components is not None:
        loaded = re.search(r"Component from Web: loaded (.*) \(component ", text)
        wanted = os.path.normcase(os.path.abspath(Path(components) / SERVED_COMPONENT_VERSION)) + os.sep
        if not loaded or not os.path.normcase(os.path.abspath(loaded.group(1).strip())).startswith(wanted):
            raise RuntimeError("the web browser was not loaded from the downloaded component in %s (%s): %s"
                               % (wanted, loaded.group(1) if loaded else "not loaded", log_path))
    return ["version %s" % version.group(1), "from %s" % source.group(1).strip(),
            "run: %s; program %s; working folder %s; elevated %s"
            % (run.group(1).strip(), run.group(2).strip(), run.group(3).strip(), run.group(4))]


def run_installed_scopes(app, build, directory, mesa, component, example=None):
    """MitCad installed by this build's installer in each scope and started
    by each launch route a session without a desktop can take (mitcad#3504):
    in each, the example's tutorial opens, is done, left and started again,
    and Component from Web opens, with the same browser component (the
    build's); in a further run of each scope that component is downloaded
    first, as at the first start after an installation (served_component;
    only a test build reads the test's server). Each run's version read and
    where it ran are printed, a failed run's too. Each run, and the
    installer just for the current user, without administrator rights
    (run_unelevated), as a person's.
    Skipped (exit code 77) without an installer newer than the build's
    mitcad.exe; the scope for all users needs administrator rights (the
    tests' VM session has them). Each installation is uninstalled again, and
    an earlier one of the same scope first (as the installer itself
    does)."""
    if sys.platform != "win32":
        raise RuntimeError("the installed-scopes runs are for Windows")
    installer = newest_installer(build)
    if installer is None or installer.stat().st_mtime < Path(app).stat().st_mtime:
        print("SKIP: no installer of this build in %s; run: cmake --build --preset dev --target package" % build)
        sys.exit(SKIPPED)
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    for name in ["source", "server", "installer.log"] + ["%s-%s" % (scope, route) for scope in INSTALLED_SCOPES
                                                        for route in (*INSTALLED_ROUTES, INSTALLED_DOWNLOAD)]:
        remove(directory / name)
    prepare_example(directory / "source", example)
    manifest = json.loads((directory / "source" / "course" / "tutorials" / EXAMPLE_TUTORIAL / "tutorial.json")
                          .read_text(encoding="utf-8"))
    source = (directory / "source" / "source.git").as_posix()
    administrator = is_administrator()
    failures = []
    records = []
    with (directory / "installer.log").open("ab") as log, contextlib.ExitStack() as server:
        routes = {route: None for route in INSTALLED_ROUTES}
        if update_test_hooks(build):
            try:
                routes[INSTALLED_DOWNLOAD] = server.enter_context(
                    served_component(build, component, directory / "server"))
            except (RuntimeError, OSError, subprocess.SubprocessError) as error:
                failures.append("%s: the web browser component could not be served: %s"
                                % (INSTALLED_DOWNLOAD, error))
        else:
            print("NOTE: no run that downloads the web browser component: this build reads no test server "
                  "(MITCAD_UPDATE_TEST_HOOKS off)")
        for scope in INSTALLED_SCOPES:
            words = INSTALLED_SCOPE_WORDS[scope]
            if scope == "all" and not administrator:
                failures.append("%s: needs administrator rights (the installer's elevation cannot be shown "
                                "here)" % words)
                continue
            try:
                uninstall(scope, log)
                # The installer's own folder of the scope (no /D=). Just for
                # the current user as a person runs it: without
                # administrator rights (it asks for none).
                command = [str(installer), "/S", "/AllUsers" if scope == "all" else "/CurrentUser"]
                if scope == "user":
                    code = run_unelevated(command, dict(os.environ), None, log, 900)
                else:
                    code = subprocess.run(command, stdout=log, stderr=subprocess.STDOUT, timeout=900).returncode
                if code:
                    raise RuntimeError("the silent install %s ended with exit code %d" % (words, code))
                install = installed_folder(scope)
                program = install / "bin" / "mitcad.exe" if install else None
                if program is None or not program.is_file():
                    raise RuntimeError("no installed mitcad.exe %s (%s)" % (words, install))
                for name in MESA_DLLS:
                    shutil.copy2(Path(mesa) / name, program.parent / name)
                for route, served in routes.items():
                    run_directory = directory / ("%s-%s" % (scope, route))
                    run_directory.mkdir()
                    script = run_directory / "installed.mitcad-ui"
                    script.write_text(installed_workflow(source, manifest, download=served is not None),
                                      encoding="utf-8")
                    arguments = ()
                    if route != "shortcut":
                        # The last page's Run: the program in the installer's
                        # folder (NSIS's output folder, the installation's).
                        folder = install
                        target = program
                    else:
                        link = start_menu_shortcut(scope, program)
                        target = Path(link["target"])
                        folder = Path(link["folder"]) if link.get("folder") else target.parent
                        arguments = tuple((link.get("arguments") or "").split())
                    try:
                        text = run_app(str(target), run_directory, "installed", None,
                                       None if served else component, script=script, arguments=arguments,
                                       extra_environment=served, cwd=str(folder), unelevated=True)
                        lines = installed_run_record(text, run_directory / "installed.log", program, folder,
                                                     run_directory / "components" if served else None)
                        records.append("%s, %s: %s" % (words, route, " | ".join(lines)))
                    except (RuntimeError, OSError, subprocess.SubprocessError) as error:
                        # Which read failed where (mitcad#3504): the run's
                        # version lines also when the workflow stopped at a
                        # refusal, in the test's own output.
                        read = version_lines(run_directory / "installed.log")
                        failures.append("%s, %s: %s%s" % (words, route, error,
                                                          "".join("\n      " + line for line in read)
                                                          or "\n      (no version read in the log)"))
                    if served:
                        # The unpacked component (hundreds of MB): the log
                        # says what was loaded.
                        try:
                            remove(run_directory / "components")
                        except OSError as error:
                            print("NOTE: the downloaded component was not removed: %s" % error)
            except (RuntimeError, OSError, subprocess.SubprocessError) as error:
                failures.append("%s: %s" % (words, error))
            finally:
                try:
                    uninstall(scope, log)
                except (RuntimeError, OSError, subprocess.SubprocessError) as error:
                    failures.append("%s: uninstall: %s" % (words, error))
    print("Administrator rights: %s" % ("yes" if administrator else "no"))
    for record in records:
        print("  " + record)
    if failures:
        for failure in failures:
            print("FAIL: " + failure)
        raise RuntimeError("%d installed run(s) or step(s) failed" % len(failures))
    print("PASS: Tutorials installed in each scope: just for the current user and for all users, started without "
          "administrator rights as the installer's last page and the Start menu shortcut start it, open the "
          "example tutorial, start it again "
          "after it was left, and open Component from Web with the same browser component%s; Windows' version read "
          "as Windows 10 or newer in each"
          % (", also right after its download" if INSTALLED_DOWNLOAD in routes else ""))


if __name__ == "__main__":
    if sys.argv[1] == "prepare":
        prepare(*sys.argv[2:4])
    elif sys.argv[1] == "verify":
        verify(sys.argv[2])
    elif sys.argv[1] == "start-page":
        run_start_page(*sys.argv[2:])
    elif sys.argv[1] == "prepare-start-page":
        prepare_start_page(*sys.argv[2:4])
    elif sys.argv[1] == "look":
        run_look(*sys.argv[2:])
    elif sys.argv[1] == "quit":
        run_quit(*sys.argv[2:])
    elif sys.argv[1] == "hold":
        run_hold(*sys.argv[2:])
    elif sys.argv[1] == "old-windows":
        run_old_windows(*sys.argv[2:])
    elif sys.argv[1] == "unread-windows":
        run_unread_windows(*sys.argv[2:])
    elif sys.argv[1] == "placement":
        run_placement(*sys.argv[2:])
    elif sys.argv[1] == "hints":
        run_hints(*sys.argv[2:])
    elif sys.argv[1] == "resume":
        run_resume(*sys.argv[2:])
    elif sys.argv[1] == "input-hint":
        run_input_hint(*sys.argv[2:])
    elif sys.argv[1] == "hold-commit":
        run_hold_commit(*sys.argv[2:])
    elif sys.argv[1] == "reopen":
        run_reopen(*sys.argv[2:])
    elif sys.argv[1] == "installed-scopes":
        run_installed_scopes(*sys.argv[2:])
    elif sys.argv[1] == "reading-themes":
        # The reading run's log of a wrapper of its own (the macOS one).
        reading_themes(Path(sys.argv[2]).read_text(encoding="utf-8", errors="replace"), sys.argv[2])
    else:
        run(*sys.argv[1:])
