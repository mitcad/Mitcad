# SPDX-License-Identifier: MIT
# check-all sources: app/webbrowser app/files/FileFormats.cpp core/ffi/src/web_downloads.rs core/model/src/document/library_parts.rs tools/cli app/files/MainWindowArrivals.cpp app/tutorials
"""Insert > Component from Web (mitcad#1579) against a page of a small HTTP
server of the test's own: a STEP file comes in as a component named after it
with its part number and in Move; a zip of two STEP files lists both and
brings in both checked, Move started once on the last (mitcad#1839); a PDF
is refused with its note; a download the server breaks off fails with its
reason in words (mitcad#1716). With Extrude open the STEP file waits, its
note says so, and it comes in with Move after Cancel (mitcad#2281; beside
Measure it comes in at once: ui-insert-during-command-test.py); downloaded once more,
it comes in once more (mitcad#2289). The downloads'
temporary folders, and MitCad's copy of the one that waited, are gone
afterwards.

MitCad at rest (mitcad#5745): its processor time over 3 s without the
driver's ticks, the main thread's and the process's, before the browser's
first opening, on its start page and with its window closed (twice)
stays under REST_MAIN_LIMIT_MS and REST_PROCESS_LIMIT_MS; the check's log
prints each rest and the browser loop's wake-ups and main loop turns. The
message band's message is closed before a rest (quiet_band, mitcad#8078).
A run that fails says how MitCad ended, the steps that failed and the same
rests in the check's log, which a second run of the test leaves as it is.

With tutorial, a test of its own: a tutorial beside Component from Web
(tutorial_workflow).

Usage: ui-component-web-test.py <app> <cli> <output folder> [<Qt's bin> [<the built web browser component>]]
       ui-component-web-test.py tutorial <app> <cli> <output folder> [<Qt's bin> [<the built web browser component>]]
       ui-component-web-test.py prepare <cli> <output folder>
       ui-component-web-test.py serve <output folder>   (until its stop file)
       ui-component-web-test.py verify <output folder>
"""
import functools
import http.server
import json
import os
from pathlib import Path
import re
import shutil
import socket
import subprocess
import sys
import tempfile
import threading
import time
from urllib.parse import unquote
import zipfile

# The browsing profile fresh in each run (tools/ui_web_profile.py, mitcad#2876).
import ui_web_profile
# No helper process of the web browser ended on a signal
# (tools/ui_web_helpers.py, mitcad#6810).
import ui_web_helpers
# The run's files on the test's own host, the logs copied to the output
# folder (tools/ui_web_work.py, mitcad#7595).
import ui_web_work
# Not the user's session logs and libraries (tools/ui_own_folders.py,
# mitcad#7812).
from ui_own_folders import own_folders

STEP = "6494K13_NO THREADS_Bearing.step"
PINS = ("PA100_pin.step", "PB200_pin.step")
# A download the test's server breaks off (mitcad#1716): no file in the site.
BROKEN = "broken.step"
# CEF's loop at rest (mitcad#5745): over this time, a loop called every
# 30 ms makes 100 regular calls by itself. At rest CEF still asks for work
# now and then (the first bundle check saw 42 requests in 3 s on the start
# page, each run at once and a regular call or two after it), so all calls
# together stay under the old loop's regular ones alone, and the regular
# calls MitCad adds under half of them. The calls CEF asks for are the
# engine's work and are not limited (check_loop_at_rest): about 30 s after
# it starts, the engine does deferred work of its own (0.94.0-rc7's release
# check: 337 requests in a closed window's 3.4 s, its profile's databases
# written meanwhile, with its background networking off), which MitCad
# runs as asked.
LOOP_REST_MS = 3000
LOOP_CALLS_LIMIT = 100
LOOP_REGULAR_LIMIT = 50
LOOP_REGULAR = "[0-9]+ work call\\(s\\) in [0-9]+ ms \\([0-9]+ asked for, ([0-9]+) regular"
# MitCad's processor time at rest (mitcad#5745), over LOOP_REST_MS with the
# driver's own ticks stopped (the step rest): before the browser's first
# opening, on its start page, with its window closed and beside a tutorial.
# Qt's main loop never waited once the browser engine had started (its
# idle source on the main loop, app/webbrowser/cef/CefMainLoop.hpp): the
# main thread used 3150 ms of each 3200 ms. At rest it now has the browser
# loop's few calls and what CEF asks for; the limits leave room for CEF's
# deferred work of its own (LOOP_REST_MS's note) and stay far under a
# whole core. On Linux fourteen rests in two checks used 1 to 67 ms of the
# main thread and 1 to 542 ms of the process; the other platforms keep wider
# limits, their values not collected yet. The process's limit is for threads
# of MitCad and the engine that work on their own, so nothing may be drawn
# during a rest (quiet_band): the rests in which nothing was drawn used 5 to
# 72 ms, and one with a single frame of the 3D view 438, 1088 and 1474 ms in
# three runs, nearly all of it in the software renderer's threads
# (mitcad#8078).
REST_MAIN_LIMIT_MS = 400 if sys.platform.startswith("linux") else 1200
REST_PROCESS_LIMIT_MS = 1200 if sys.platform.startswith("linux") else 2400
# The tutorial beside Component from Web (tutorial_workflow): a page of the
# test's own with one link that answers in the log.
TUTORIAL = "beside-web"
TUTORIAL_PAGE = """<!doctype html>
<html><head><meta charset="utf-8"><title>Beside the web</title></head><body>
<h1>Beside the web</h1>
<p><a href="#hello" onclick="hello(); return false;">Say hello</a></p>
<script>
var count = 0;
function hello() { count += 1; console.log('mitcad:tutorial:hello ' + count); }
console.log('mitcad:tutorial:beside the web loaded');
</script>
</body></html>
"""
# The test driver's pacing of this test's own runs (mitcad#7275): a 10 ms
# tick and a 50 ms settle after an input instead of the driver's 50 and
# 250 ms, as tools/ui-chat-test.py's FAST_PACING: every one of the runs'
# more than 300 steps waits for a tick, and the step after an input for the
# settle too, on every host. The steps wait for the log's lines, the widgets
# and the model; the "nothing happens" windows (sleep) and the rests (rest)
# are steps of their own and as long as before. The tests that take
# environment_for() keep the driver's default, except the installation's
# (ui-component-web-update-test.py install); the caller's own values win.
PACING = {"MITCAD_TEST_STEP_MS": "10", "MITCAD_TEST_SETTLE_MS": "50"}
# A new untitled design in a window of its own (the open one is modified):
# New Design asks for the preset every time in the test's fresh profile.
NEW_DESIGN = [
    "command file.new_design",
    "focus-dialog '^(New Design|Choose a design preset[.])$'",
    "button '^Hybrid$' newDesignPresetHybrid",
    "focus-main",
    "wait-log '^New Design preset: hybrid \\(asked\\)$' 10",
    "wait-log '^Document window created: ' 30",
]


def pace(environment):
    """PACING, where the caller set no pacing of its own."""
    for variable, value in PACING.items():
        environment.setdefault(variable, value)


def prepare(cli, directory, environment=None):
    """The site's files: three STEP files MitCad exports, a zip of two of
    them with a text file, a PDF and the page that links them; the browsing
    profile fresh."""
    directory.mkdir(parents=True, exist_ok=True)
    for name in ("site", "downloads"):
        shutil.rmtree(directory / name, ignore_errors=True)
    ui_web_profile.fresh(directory / "profile")
    site = directory / "site"
    site.mkdir()
    parts = directory / "parts"
    parts.mkdir(exist_ok=True)
    commands = []
    for index, (name, length) in enumerate(((STEP, 30), (PINS[0], 10), (PINS[1], 20)), start=1):
        commands += [{"cmd": "add_feature", "def": {
                         "type": "box", "plane": {"type": "origin", "plane": "xy"},
                         "corner": [0, 0], "length": length, "width": 10, "height": 10,
                         "operation": "new_body"}},
                     {"cmd": "export", "path": str(parts / name), "bodies": ["F%d.b0" % index],
                      "format": "step"}]
    fixture = directory / "parts.json"
    fixture.write_text(json.dumps(commands), encoding="utf-8")
    with (directory / "setup.log").open("wb") as log:
        subprocess.run([cli, "run", str(fixture)], check=True, env=environment, stdout=log,
                       stderr=subprocess.STDOUT, timeout=120)
    shutil.copyfile(parts / STEP, site / STEP)
    with zipfile.ZipFile(site / "pins.zip", "w", zipfile.ZIP_DEFLATED) as archive:
        for name in PINS:
            archive.write(parts / name, "pins/" + name)
        archive.writestr("pins/readme.txt", "Two pins.\n")
    (site / "datasheet.pdf").write_bytes(b"%PDF-1.4\n1 0 obj\n<< /Type /Catalog >>\nendobj\n%%EOF\n")
    (site / "index.html").write_text(
        "<!doctype html><html><head><meta charset=\"utf-8\"><title>Parts</title></head><body>"
        "<h1>Parts</h1><ul>"
        "<li><a href=\"6494K13_NO%20THREADS_Bearing.step\">Bearing 6494K13</a></li>"
        "<li><a href=\"pins.zip\">Pins (zip)</a></li>"
        "<li><a href=\"datasheet.pdf\">Datasheet</a></li>"
        "<li><a href=\"" + BROKEN + "\">Broken download</a></li>"
        "</ul></body></html>\n", encoding="utf-8")


class Handler(http.server.SimpleHTTPRequestHandler):
    """The site's files, each but the page as an attachment, as a supplier's
    download links send them; BROKEN a download the server breaks off."""

    def do_GET(self):
        if self.path.split("?")[0] == "/" + BROKEN:
            self.broken()
        else:
            super().do_GET()

    def broken(self):
        """A STEP file the server stops sending after its first part
        (mitcad#1716): the connection closed long before its length. It has
        a validator (ETag), so the browser interrupts it rather than taking
        what came as the whole file, and may ask for the rest, which the
        server refuses: the download fails either way."""
        if self.headers.get("Range"):
            self.send_response(403)
            self.send_header("Content-Length", "0")
            self.end_headers()
            return
        part = b"ISO-10303-21;\nHEADER;\n" + b"/* the first part of a larger file */\n" * 100
        self.send_response(200)
        self.send_header("Content-Type", "application/octet-stream")
        self.send_header("Content-Length", str(len(part) * 50))
        self.send_header("ETag", '"broken-1"')
        self.send_header("Accept-Ranges", "bytes")
        self.end_headers()
        self.wfile.write(part)
        self.wfile.flush()
        self.close_connection = True
        try:
            self.connection.shutdown(socket.SHUT_RDWR)
        except OSError:
            pass

    def end_headers(self):
        name = self.path.split("?")[0].rsplit("/", 1)[-1]
        if name and not name.endswith(".html"):
            self.send_header("Content-Disposition", 'attachment; filename="%s"' % unquote(name))
        super().end_headers()

    def log_message(self, format, *args):
        with open(self.server.log_path, "a", encoding="utf-8") as log:
            log.write("%s\n" % (format % args))


def start_server(directory):
    server = http.server.ThreadingHTTPServer(
        ("127.0.0.1", 0), functools.partial(Handler, directory=str(directory / "site")))
    server.log_path = str(directory / "server.log")
    thread = threading.Thread(target=server.serve_forever, daemon=True)
    thread.start()
    return server


def quiet_band():
    """The message shown in the message band closed with its close button,
    and the view drawn without it (mitcad#8078). A message goes by itself
    after 6 s, which lays the window out again and draws the whole 3D view
    once: "Command canceled." of the last download's Move went in the middle
    of the second closed window's rest in all three runs read, and the software
    renderer's threads, one a core, used up to 1.4 s for that frame. The
    steps go to the main window. With no message shown they do nothing."""
    return [
        "invoke-widget messageBandClose click",
        "expect-widget-property messageBandClose visible false",
        # The layout and the frame: they were done 0.3 s after the message
        # had gone.
        "sleep 1000",
    ]


def rest(name):
    """MitCad at rest over LOOP_REST_MS without the driver's ticks
    (mitcad#5745): its processor time, the main thread's and the whole
    process's, logged as <name> and held under the limits."""
    return [
        "log-process-time %sbefore" % name,
        "rest %d" % LOOP_REST_MS,
        "log-process-time %s" % name,
        "expect-less ${%smain} %d" % (name, REST_MAIN_LIMIT_MS),
        "expect-less ${%s} %d" % (name, REST_PROCESS_LIMIT_MS),
    ]


def workflow(port):
    """The in-process test driver's steps (MITCAD_TEST_INPUT)."""
    host = "http://127\\.0\\.0\\.1:%d" % port
    step = STEP.replace(".", "\\.")
    name = STEP[:-len(".step")]
    lines = [
        "wait-idle",
        "capture-undo-depth before",
        # The design at rest before the browser's first opening (mitcad#5745).
        *quiet_band(),
        *rest("beforeopen"),
        "mark",
        "command insert.component_web",
        "focus-dialog '^Component from Web$'",
        "expect-log '^Component browser opened: 0 site\\(s\\)$' 20",
        # The engine's own background requests to the internet off
        # (CefEngine.cpp): the loop's calls at rest below are MitCad's, not
        # replies to them, also where the test host reaches the internet.
        "expect-log '^Component browser: no background networking \\(engine "
        "updates and services off\\)$' 1",
        # The start page loaded first, so that nothing of it can come after the
        # address typed below.
        "expect-log '^Component browser load end data:' 60",
        # The start page at rest (mitcad#5745): CEF's loop goes quiet, and
        # over 3 s it is called a few times, not every 30 ms; MitCad's main
        # thread is not busy (Qt's main loop waits).
        "mark",
        "wait-log '^Component browser loop: quiet, ' 30",
        "invoke-widget componentBrowser logLoop",
        *rest("startpage"),
        "mark",
        "invoke-widget componentBrowser logLoop",
        # All calls against CEF's requests: check_loop_at_rest.
        "capture restcalls '^Component browser loop \\(asked\\): ([0-9]+) work call' 10",
        "capture restregular '^Component browser loop \\(asked\\): %s' 10" % LOOP_REGULAR,
        "expect-less ${restregular} %d" % LOOP_REGULAR_LIMIT,
        # The page of the test's server.
        "mark",
        "focus-widget componentBrowserAddress",
        "type http://127.0.0.1:%d/index.html" % port,
        "key Return",
        "expect-log '^Component browser page: %s/index\\.html \\(4 links\\)$' 60" % host,
        # The STEP file: a component named after it, its part number, in Move.
        "mark",
        "invoke-widget componentBrowser clickLink 'Bearing 6494K13'",
        "expect-log '^Component browser download: %s from %s/' 30" % (step, host),
        "expect-log '^Component from Web: inserted %s as component %s \\(C[0-9]+, occurrence O[0-9]+, "
        "1 body\\(ies\\)\\), part number 6494K13$' 60" % (step, name),
        "expect-log '^Command Move/Copy started$' 20",
        "expect-log '^Component browser removed the temporary files of %s$' 20" % step,
        # (the bodies and their total volume: the 30 x 10 x 10 mm block)
        "expect-model-bodies 1 3000",
        "expect-undo-depth ${before} 1",
        "focus-main",
        "key Escape",
        "expect-log '^Command Move/Copy cancelled$' 20",
        # The zip: both STEP files listed (not its text file), both checked
        # brought in, and Move started once, after the last (mitcad#1839).
        "focus-dialog '^Component from Web$'",
        "mark",
        "invoke-widget componentBrowser clickLink 'Pins (zip)'",
        "expect-log '^Component browser zip pins\\.zip: 2 file\\(s\\) MitCad imports: "
        "pins/PA100_pin\\.step \\([0-9]+ bytes\\) \\| pins/PB200_pin\\.step \\([0-9]+ bytes\\); 1 other\\(s\\)$' 60",
        "focus-dialog '^Files in pins\\.zip$' 20",
        "expect-widget-property componentBrowserZipFiles topLevelItemCount 2",
        "focus-widget componentBrowserZipFiles",
        "key space",
        "expect-log '^Component browser zip picked: pins/PA100_pin\\.step$'",
        "key Down",
        "key space",
        "expect-log '^Component browser zip picked: pins/PA100_pin\\.step \\| pins/PB200_pin\\.step$'",
        "button '^Import$'",
        "expect-log '^Component from Web: inserted PA100_pin\\.step as component PA100_pin \\(C[0-9]+, "
        "occurrence O[0-9]+, 1 body\\(ies\\)\\), part number PA100$' 60",
        "expect-log '^Component from Web: inserted PB200_pin\\.step as component PB200_pin \\(C[0-9]+, "
        "occurrence O[0-9]+, 1 body\\(ies\\)\\), part number PB200$' 60",
        "expect-log '^Command Move/Copy started$' 20",
        "expect-log '^Component browser removed the temporary files of pins\\.zip$' 20",
        "wait-idle",
        # Neither file refused for the Move of the other, and Move on once:
        # none of it ended (to start again) before Escape below.
        "expect-no-log '^Component browser could not import'",
        "expect-no-log '^Component from Web: Move did not start'",
        "expect-no-log '^Command Move/Copy (?!started$)'",
        "expect-model-bodies 3 6000",
        "expect-undo-depth ${before} 3",
        "focus-main",
        "key Escape",
        "expect-log '^Command Move/Copy cancelled$' 20",
        # The PDF: refused with its note, nothing imported.
        "focus-dialog '^Component from Web$'",
        "mark",
        "invoke-widget componentBrowser clickLink 'Datasheet'",
        "expect-log '^Component browser refused datasheet\\.pdf from %s/datasheet\\.pdf: "
        "MitCad cannot import PDF documents \\(\\.pdf\\)\\.$' 30" % host,
        "expect-widget-property componentBrowserNote text 'MitCad cannot import PDF documents (.pdf).'",
        "expect-no-log '^Component browser download: datasheet'",
        # A download the server breaks off (mitcad#1716): it fails, and the
        # note says why in words (no number); the browser's interrupt code
        # only in the log.
        "mark",
        "invoke-widget componentBrowser clickLink 'Broken download'",
        "expect-log '^Component browser download: broken\\.step from %s/' 30" % host,
        "expect-log '^Component browser download [0-9]+: interrupted, [0-9]+ of [-0-9]+ bytes, "
        "interrupted after [0-9]+ bytes \\(reason [0-9]+\\), ' 90",
        "expect-log '^Component browser download of broken\\.step failed: [^0-9]+$' 30",
        "expect-no-log '^Component from Web: inserted broken'",
        "focus-main",
        "expect-model-bodies 3 6000",
        "expect-undo-depth ${before} 3",
        # Extrude open: the download waits, its note says so and nothing
        # comes in; its own temporary files go (MitCad keeps a copy); after
        # Cancel it comes in, with Move.
        "mark",
        "command solid.extrude",
        "expect-log '^Command Extrude started' 20",
        "focus-dialog '^Component from Web$'",
        "invoke-widget componentBrowser clickLink 'Bearing 6494K13'",
        "expect-log '^Component from Web: %s waits until Extrude is finished or canceled$' 60" % step,
        "expect-widget-property componentBrowserNote text '%s comes in when Extrude is finished or canceled.'"
        % STEP,
        "expect-log '^Component browser removed the temporary files of %s$' 20" % step,
        "expect-no-log '^Component from Web: inserted'",
        "expect-no-log '^Component browser (could not import|could not read|refused)'",
        "expect-model-bodies 3 6000",
        "focus-main",
        "key Escape",
        "expect-log '^Command Extrude cancelled$' 20",
        "expect-log '^%s comes in now that Extrude closed$' 20" % step,
        "expect-log '^Component from Web: inserted %s as component .* \\(C[0-9]+, occurrence O[0-9]+, "
        "1 body\\(ies\\)\\), part number 6494K13$' 60" % step,
        "expect-log '^Component browser note: Imported %s\\.$' 20" % step,
        "expect-log '^Command Move/Copy started$' 20",
        "expect-model-bodies 4 9000",
        "expect-undo-depth ${before} 4",
        "focus-main",
        "key Escape",
        "expect-log '^Command Move/Copy cancelled$' 20",
        # The same file once more, its earlier downloads' files all gone
        # (mitcad#2289): it comes in once, from a file of its own; no report
        # of an earlier one starts an import of a file that is gone.
        "mark",
        "focus-dialog '^Component from Web$'",
        "invoke-widget componentBrowser clickLink 'Bearing 6494K13'",
        "expect-log '^Component from Web: inserted %s as component .* \\(C[0-9]+, occurrence O[0-9]+, "
        "1 body\\(ies\\)\\), part number 6494K13$' 60" % step,
        "expect-log '^Command Move/Copy started$' 20",
        "expect-log '^Component browser removed the temporary files of %s$' 20" % step,
        "expect-widget-property componentBrowserNote text 'Imported %s.'" % STEP,
        "wait-idle",
        "expect-no-log '^Component browser (could not import|could not read|refused)'",
        "expect-model-bodies 5 12000",
        "expect-undo-depth ${before} 5",
        "focus-main",
        "key Escape",
        "expect-log '^Command Move/Copy cancelled$' 20",
    ]
    lines += rest_and_reopen(port)
    lines += ["quit"]
    return "\n".join(lines) + "\n"


def rest_and_reopen(port):
    """CEF's loop at rest (mitcad#5745): the window closed with its close
    button and opened again, twice, its hidden browser calling the
    loop a few times over 3 s, not every 30 ms, and the page as it was
    (no load, its address); a second design's browser closed with its design
    while the first's is open, then a page loaded and a download that comes
    in once; a third design's browser still being made as MitCad quits (the
    clean end: run checks the log)."""
    host = "http://127\\.0\\.0\\.1:%d" % port
    address = "http://127.0.0.1:%d/index.html" % port
    step = STEP.replace(".", "\\.")
    # The message of the Move cancelled last, before both rests below.
    lines = quiet_band()
    for _ in range(2):
        lines += [
            "focus-dialog '^Component from Web$'",
            "mark",
            "invoke-widget componentBrowser close",
            "expect-log '^Component browser loop \\(window open\\): ' 10",
            "focus-main",
            # MitCad at rest again, under the limits of every rest.
            *rest("closed"),
            "mark",
            "command insert.component_web",
            "focus-dialog '^Component from Web$' 20",
            # All calls against CEF's requests: check_loop_at_rest.
            "capture closedcalls '^Component browser loop \\(window closed\\): ([0-9]+) work call' 10",
            "capture closedregular '^Component browser loop \\(window closed\\): %s' 10" % LOOP_REGULAR,
            "expect-less ${closedregular} %d" % LOOP_REGULAR_LIMIT,
            "expect-widget-property componentBrowserAddress text '%s'" % address,
            "sleep 500",
            "expect-no-log '^Component browser (load end|navigates to|open: )'",
        ]
    lines += [
        # A second design and its own browser, the first's closed meanwhile.
        "mark",
        "invoke-widget componentBrowser close",
        "expect-log '^Component browser loop \\(window open\\): ' 10",
        "focus-main",
        "capture-document-window first",
        *NEW_DESIGN,
        "wait-idle",
        "capture-document-window second",
        "mark",
        "command insert.component_web",
        "focus-dialog '^Component from Web$' 20",
        "expect-log '^Component browser opened: 0 site\\(s\\)$' 20",
        "expect-log '^Component browser load end data:' 60",
        # The first design's browser open again, and the second design closed
        # with its browser meanwhile: CEF closes that browser and goes on
        # with the first's.
        "focus-document-window first",
        "command insert.component_web",
        "mark",
        "close-document second",
        "expect-document-window-gone second",
        "expect-document-windows 1",
        "expect-log '^Component browser: a browser closed, 1 left open$' 30",
        "focus-document-window first",
        "focus-dialog '^Component from Web$' 20",
        "expect-widget-property componentBrowserAddress text '%s'" % address,
        # A page loaded there, and a download that comes in once.
        "mark",
        "focus-widget componentBrowserAddress",
        "key Ctrl+A",
        "type %s" % address,
        "expect-widget-property componentBrowserAddress text '%s'" % address,
        "key Return",
        "expect-log '^Component browser page: %s/index\\.html \\(4 links\\)$' 60" % host,
        "mark",
        "invoke-widget componentBrowser clickLink 'Bearing 6494K13'",
        "expect-log '^Component from Web: inserted %s as component .* \\(C[0-9]+, occurrence O[0-9]+, "
        "1 body\\(ies\\)\\), part number 6494K13$' 60" % step,
        "expect-log '^Command Move/Copy started$' 20",
        "expect-log '^Component browser removed the temporary files of %s$' 20" % step,
        "wait-idle",
        "sleep 1000",
        "expect-no-log '^Component browser (could not import|could not read|refused)'",
        "expect-model-bodies 6 15000",
        "expect-undo-depth ${before} 6",
        "focus-main",
        "key Escape",
        "expect-log '^Command Move/Copy cancelled$' 20",
        # A third design whose browser is asked for just before the quit:
        # CEF ends after it has been made and closed.
        "mark",
        *NEW_DESIGN,
        "wait-idle",
        "command insert.component_web",
    ]
    return lines


def git(folder, *args):
    subprocess.run(["git", "-c", "user.name=MitCad tests", "-c", "user.email=tests@example.invalid",
                    "-c", "core.autocrlf=false", *args], cwd=folder, check=True, stdout=subprocess.DEVNULL,
                   stderr=subprocess.STDOUT, timeout=60)


def prepare_tutorial(directory):
    """The tutorial beside Component from Web (TUTORIAL_PAGE) in a tutorials
    repository of the test's own, cloned bare: the run's only source, as
    tools/ui-tutorials-test.py makes its own. Returns the bare clone."""
    course = directory / "course"
    tutorial = course / "tutorials" / TUTORIAL
    tutorial.mkdir(parents=True)
    (course / "mitcad-tutorials.json").write_text(json.dumps(
        {"format": "mitcad-tutorials", "version": 1, "name": "Web test tutorials"}), encoding="utf-8")
    (tutorial / "tutorial.json").write_text(json.dumps(
        {"id": TUTORIAL, "title": "Beside the web", "language": "en", "version": "1.0", "min_mitcad": "0.1.0",
         "license": "CC0-1.0", "description": "A page beside Component from Web.", "start": "index.html"}),
        encoding="utf-8")
    (tutorial / "index.html").write_text(TUTORIAL_PAGE, encoding="utf-8")
    git(course, "init", "-q")
    git(course, "add", "-A")
    git(course, "commit", "-q", "-m", "Beside the web")
    source = directory / "source.git"
    git(directory, "clone", "-q", "--bare", str(course), str(source))
    return source


def tutorial_workflow(port, source):
    """A tutorial as the other active view (mitcad#5745), in a run of its own,
    as a tutorial of a source other than MitCad's public repository opens
    only in a browser engine started for a tutorial: the tutorial opened
    first, Component from Web then in the same engine; its window closed
    while the tutorial is active, whose page still answers, and MitCad at
    rest with both; Component from Web again with its page as it was, a page
    loaded and a download that comes in once; the tutorial left while the
    browser's window is open, whose browser goes on (another download in
    once); the last browser closed and MitCad at rest; a clean end (run
    checks the log: the tutorial's private context finished closing)."""
    host = "http://127\\.0\\.0\\.1:%d" % port
    address = "http://127.0.0.1:%d/index.html" % port
    step = STEP.replace(".", "\\.")
    inserted = ("expect-log '^Component from Web: inserted %s as component .* \\(C[0-9]+, occurrence O[0-9]+, "
                "1 body\\(ies\\)\\), part number 6494K13$' 60" % step)
    lines = [
        "wait-idle",
        "set-setting tutorials/sources '%s'" % json.dumps([source]),
        "mark",
        "command help.tutorials",
        "expect-log '^Start page section: tutorials$' 20",
        "expect-log '^Library fetched: tutorials Web test tutorials \\(\\) from ' 60",
        "expect-log '^Tutorials: listed %s \\(Beside the web\\) from .*: not started$' 30" % TUTORIAL,
        "wait-idle",
        "mark",
        "button '^Start$' tutorialStart_%s" % TUTORIAL,
        "expect-log '^Tutorial: installed %s 1\\.0 \\(2 files\\) into ' 30" % TUTORIAL,
        "expect-log '^Tutorial: opened Beside the web ' 30",
        "focus-main",
        "expect-log '^Component browser: started for a tutorial' 60",
        "expect-log '^Tutorial page loaded: file:.*/%s/index\\.html \\(bridge: yes\\)$' 90" % TUTORIAL,
        "expect-log '^Tutorial page says: beside the web loaded$' 30",
        "wait-idle",
        "capture-undo-depth before",
        # Component from Web in the same engine, beside the tutorial.
        "mark",
        "command insert.component_web",
        "focus-dialog '^Component from Web$' 20",
        "expect-log '^Component browser opened: 0 site\\(s\\)$' 20",
        "expect-log '^Component browser load end data:' 60",
        # Its window closed while the tutorial is active: the tutorial's page
        # goes on, also after MitCad rested with both.
        "mark",
        "invoke-widget componentBrowser close",
        "expect-log '^Component browser loop \\(window open\\): ' 10",
        "focus-main",
        "mark",
        "invoke-widget tutorialPage clickLink 'Say hello'",
        "expect-log '^Tutorial page says: hello 1$' 30",
        *quiet_band(),
        *rest("besidetutorial"),
        "mark",
        "invoke-widget tutorialPage clickLink 'Say hello'",
        "expect-log '^Tutorial page says: hello 2$' 30",
        # Component from Web again: its page as it was (no load), then a page
        # loaded and a download that comes in once.
        "mark",
        "command insert.component_web",
        "focus-dialog '^Component from Web$' 20",
        "sleep 500",
        "expect-no-log '^Component browser (load end|navigates to|open: )'",
        "mark",
        "focus-widget componentBrowserAddress",
        "type %s" % address,
        "key Return",
        "expect-log '^Component browser page: %s/index\\.html \\(4 links\\)$' 60" % host,
        "mark",
        "invoke-widget componentBrowser clickLink 'Bearing 6494K13'",
        inserted,
        "expect-log '^Command Move/Copy started$' 20",
        "expect-log '^Component browser removed the temporary files of %s$' 20" % step,
        "wait-idle",
        "sleep 1000",
        "expect-no-log '^Component browser (could not import|could not read|refused)'",
        "expect-model-bodies 1 3000",
        "expect-undo-depth ${before} 1",
        "focus-main",
        "key Escape",
        "expect-log '^Command Move/Copy cancelled$' 20",
        # The tutorial left while the browser's window is open: its browser
        # closes (its private context drains in the background), the other
        # goes on.
        "mark",
        "command help.leave_tutorial",
        "expect-log '^Tutorial: pane closed$' 20",
        "expect-log '^Component browser: a browser closed, 1 left open$' 30",
        "focus-dialog '^Component from Web$' 20",
        "mark",
        "invoke-widget componentBrowser clickLink 'Bearing 6494K13'",
        inserted,
        "expect-log '^Command Move/Copy started$' 20",
        "expect-log '^Component browser removed the temporary files of %s$' 20" % step,
        "wait-idle",
        "sleep 1000",
        "expect-no-log '^Component browser (could not import|could not read|refused)'",
        "expect-model-bodies 2 6000",
        "expect-undo-depth ${before} 2",
        "focus-main",
        "key Escape",
        "expect-log '^Command Move/Copy cancelled$' 20",
        # The last browser's window closed: MitCad at rest.
        "focus-dialog '^Component from Web$'",
        "mark",
        "invoke-widget componentBrowser close",
        "expect-log '^Component browser loop \\(window open\\): ' 10",
        "focus-main",
        *quiet_band(),
        *rest("lastclosed"),
        "quit",
    ]
    return "\n".join(lines) + "\n"


PROCESS_TIME = re.compile(r"^TestDriver: process time ([a-z]+): ([0-9]+) ms in ([0-9]+) ms, main thread ([0-9]+) ms$")
LOOP_TURNS = re.compile(r"^Component browser loop \(([^)]*)\): .*?MitCad's processor time ([0-9]+|unknown)"
                        r"(?: ms)?; .*?Qt's main event loop woken ([0-9]+) time\(s\)"
                        r"(?:; Qt's main loop turned ([0-9]+) time\(s\))?"
                        r"(?:; the busiest threads: ([^;]*))?")


def rest_summary(text, run_name):
    """The rests' processor times and the browser loop's reports' wake-ups
    and main loop turns (mitcad#5745), printed for the check's log: the
    before and after of the busy main loop, and the threads that used the
    most of the time (Linux, mitcad#8078). The driver's own lines of the
    steps over 1 s too, as they are: the check's table of slow steps
    (tools/testrun/src/slow_steps.rs) and so the check history read them
    (mitcad#7275)."""
    for line in text.splitlines():
        if line.startswith("TestDriver: slow step "):
            print(line)
            continue
        match = PROCESS_TIME.match(line)
        if match and not match.group(1).endswith("before"):
            print("%s: rest %s: MitCad %s ms in %s ms, its main thread %s ms"
                  % (run_name, match.group(1), match.group(2), match.group(3), match.group(4)))
            continue
        match = LOOP_TURNS.match(line)
        if match:
            print("%s: browser loop (%s): MitCad %s ms, Qt's main loop woken %s times, turned %s times%s"
                  % (run_name, match.group(1), match.group(2), match.group(3), match.group(4) or "(not counted)",
                     "; the busiest threads: " + match.group(5) if match.group(5) else ""))
    for line in text.splitlines():
        if line.startswith("Component browser: main loop: "):
            print("%s: %s" % (run_name, line))


def check_end(code, text, run_name, log_path):
    """An error when the run did not come to its quit with exit code 0 and
    no failed step: it says how MitCad ended and which steps failed, after
    the rests (mitcad#8078). The run's log alone does not keep them: the
    test runner may run a failed test once more, and that run's log takes
    its place."""
    failed = ui_web_helpers.failure(code, text)
    if failed:
        rest_summary(text, run_name)
        raise RuntimeError("%s: the UI workflow failed: %s (%s)" % (run_name, failed, log_path))


def run_tutorial(app, folder, output, port, qt_bin=None, component=None):
    """The run of tutorial_workflow with its files in `folder`, on the page
    server of `tutorial`; its log is copied to `output`."""
    with tempfile.TemporaryDirectory(prefix="tutorial-", dir=folder) as temporary:
        temporary = Path(temporary)
        source = prepare_tutorial(temporary)
        script = folder / "tutorial.mitcad-ui"
        script.write_text(tutorial_workflow(port, source.as_posix()), encoding="utf-8")
        environment = environment_for(folder, temporary, qt_bin, component)
        environment.update(MITCAD_TEST_INPUT=str(script),
                           MITCAD_LIBRARIES_DIR=str(temporary / "cache"),
                           MITCAD_TUTORIALS_DIR=str(temporary / "installed"),
                           # The test's source is not MitCad's public
                           # repository: its tutorial opens without the
                           # browser's sandbox in this test run (mitcad#2679).
                           MITCAD_TEST_UNSANDBOXED_TUTORIALS="1")
        pace(environment)
        log_path = folder / "tutorial.log"
        started = time.time()
        with log_path.open("wb") as log:
            result = subprocess.run([app, "--ui=qt", "--no-native-dialogs", "--no-recovery", "--no-mcp"],
                                    env=environment, stdout=log, stderr=subprocess.STDOUT, timeout=360)
        text = log_path.read_text(encoding="utf-8", errors="replace")
        check_end(result.returncode, text, "Component from Web beside a tutorial", output / log_path.name)
        check_clean_end(text)
        rest_summary(text, "beside a tutorial")
        ui_web_helpers.check(text, started, output / log_path.name)
    downloads = folder / "downloads"
    left = [str(path) for path in downloads.rglob("*")] if downloads.exists() else []
    if left:
        raise RuntimeError("the downloads' temporary files were left behind beside the tutorial: " + ", ".join(left))


def check_clean_end(text):
    """CEF ended at the quit with every browser closed, those still being
    made too (mitcad#5139, mitcad#5745), and the loop's reports there."""
    for needed in ("Component browser: CEF shuts down with ", "Component browser loop (at the shutdown): ",
                   "Component browser: CEF ended"):
        if needed not in text:
            raise RuntimeError("the log has no line '" + needed + "...': CEF did not end cleanly")
    for refused in ("did not close before CEF ended", "were still being made when CEF ended",
                    "did not finish closing"):
        if refused in text:
            raise RuntimeError("CEF did not end cleanly: " + refused)


LOOP_AT_REST = re.compile(r"^Component browser loop \((asked|window closed)\): ([0-9]+) work call\(s\) in "
                          r"[0-9]+ ms .*?, ([0-9]+) request\(s\) of CEF ")


def check_loop_at_rest(text):
    """CEF's loop at rest (mitcad#5745), on the start page and in each closed
    window: the calls MitCad makes besides the ones CEF asks for stay under
    LOOP_CALLS_LIMIT (the driver checks the regular ones against
    LOOP_REGULAR_LIMIT). CEF's own requests are the engine's work, not
    limited: MitCad runs them as asked (LOOP_REST_MS's note). The first
    report asked for ends the start page's load, not a rest."""
    found = 0
    asked = 0
    for line in text.splitlines():
        match = LOOP_AT_REST.match(line)
        if not match:
            continue
        if match.group(1) == "asked":
            asked += 1
            if asked == 1:
                continue
        found += 1
        calls, requests = int(match.group(2)), int(match.group(3))
        if calls - requests >= LOOP_CALLS_LIMIT:
            raise RuntimeError("CEF's loop at rest (%s): %d work calls for %d requests of CEF, %d of MitCad's own, "
                               "not less than %d" % (match.group(1), calls, requests, calls - requests,
                                                     LOOP_CALLS_LIMIT))
    # The start page once, a closed window twice (rest_and_reopen).
    if found < 3:
        raise RuntimeError("the log has %d reports of CEF's loop at rest, not 3" % found)


def serve(directory):
    """For the macOS wrapper: serves until <output>/stop exists, the
    driver's steps written once the port is known."""
    directory = Path(directory).resolve()
    (directory / "stop").unlink(missing_ok=True)
    server = start_server(directory)
    (directory / "web.mitcad-ui").write_text(workflow(server.server_address[1]), encoding="utf-8")
    try:
        while not (directory / "stop").exists():
            time.sleep(0.2)
    finally:
        server.shutdown()


def verify(directory, log=None):
    """What the server was asked for, and that no temporary file is left;
    with the application's log (the macOS wrapper), CEF's clean end too."""
    directory = Path(directory)
    if log is not None:
        check_clean_end(Path(log).read_text(encoding="utf-8", errors="replace"))
    served = (directory / "server.log").read_text(encoding="utf-8")
    for request in ("GET /index.html", "GET /6494K13_NO%20THREADS_Bearing.step", "GET /pins.zip",
                    "GET /datasheet.pdf", "GET /" + BROKEN):
        if request not in served:
            raise RuntimeError("the test's server was not asked for " + request + ": " + served)
    downloads = directory / "downloads"
    left = [str(path) for path in downloads.rglob("*")] if downloads.exists() else []
    if left:
        raise RuntimeError("the downloads' temporary files were left behind: " + ", ".join(left))


def environment_for(directory, temporary, qt_bin=None, component=None):
    environment = dict(os.environ)
    if qt_bin:
        environment["PATH"] = qt_bin + os.pathsep + environment.get("PATH", "")
    for variable in ("SETTINGS", "AUTOSAVE", "PROJECTS", "THUMBNAIL", "CRASH"):
        environment["MITCAD_" + variable + "_DIR"] = str(Path(temporary) / variable.lower())
    own_folders(environment, temporary, directory)
    environment.update(MITCAD_RESULT_STORE="off", MITCAD_START_PAGE="0", MITCAD_NEW_DESIGN_VIEW="0", MITCAD_LANGUAGE="en",
                       MITCAD_NO_UPDATE_CHECK="1", QT_FORCE_STDERR_LOGGING="1",
                       # The browser loop's reports name the main thread's
                       # events and timers (mitcad#5745).
                       MITCAD_TEST_LOOP_EVENTS="1",
                       MITCAD_WEB_DOWNLOADS_DIR=str(directory / "downloads"),
                       MITCAD_WEB_PROFILE_DIR=str(directory / "profile"),
                       # Never the user's installed components.
                       MITCAD_BROWSER_COMPONENTS_DIR=str(directory / "components"))
    # No lock of Chromium's left in the profile by an earlier run, here or on
    # another host of the test cluster (mitcad#2876).
    ui_web_profile.drop_locks(directory / "profile")
    # The web browser component the build made (no download): CEF paints in
    # software and runs without its sandbox there.
    if component:
        environment["MITCAD_BROWSER_COMPONENT_DIR"] = str(component)
    return environment


def run_in(app, cli, directory, output, qt_bin, component):
    """The run with its files in `directory`; its log is copied to `output`."""
    prepare(cli, directory, environment_for(directory, directory, qt_bin))
    server = start_server(directory)
    try:
        script = directory / "web.mitcad-ui"
        script.write_text(workflow(server.server_address[1]), encoding="utf-8")
        with tempfile.TemporaryDirectory(prefix="settings-", dir=directory) as temporary:
            environment = environment_for(directory, temporary, qt_bin, component)
            environment["MITCAD_TEST_INPUT"] = str(script)
            pace(environment)
            log_path = directory / "web.log"
            with log_path.open("wb") as log:
                result = subprocess.run([app, "--ui=qt", "--no-native-dialogs", "--no-recovery", "--no-mcp"],
                                        env=environment, stdout=log, stderr=subprocess.STDOUT, timeout=360)
            text = log_path.read_text(encoding="utf-8", errors="replace")
            check_end(result.returncode, text, "Component from Web", output / log_path.name)
            check_clean_end(text)
            check_loop_at_rest(text)
            rest_summary(text, "Component from Web")
    finally:
        server.shutdown()
    verify(directory)


def run(app, cli, directory, qt_bin=None, component=None):
    output = Path(directory).resolve()
    with ui_web_work.work_folder(output, ("setup.log", "server.log", "web.log", "profile/cef.log")) as work:
        run_in(app, cli, work, output, qt_bin, component)
    print("PASS: Component from Web: a STEP as a numbered component in Move, a zip's two checked files with one Move, "
          "a PDF refused, a broken-off download failed with its reason in words, "
          "waiting while Extrude is open, temporary files removed; CEF's loop quiet on the start page and while "
          "the window is closed, MitCad at rest there within its limits, the page kept on reopening, "
          "a second design's browser closed while the first's works, a download in once after it, and a clean "
          "end with a browser being made")


def tutorial(app, cli, directory, qt_bin=None, component=None):
    """The run beside a tutorial, on a site and a page server of its own."""
    output = Path(directory).resolve()
    with ui_web_work.work_folder(output, ("setup.log", "server.log", "tutorial.log", "profile/cef.log")) as work:
        prepare(cli, work, environment_for(work, work, qt_bin))
        server = start_server(work)
        try:
            run_tutorial(app, work, output, server.server_address[1], qt_bin, component)
        finally:
            server.shutdown()
    print("PASS: Component from Web beside a tutorial: the browser's window closed while the tutorial answers, "
          "MitCad at rest, a download in once, the tutorial left while the browser goes on, and a clean end")


if __name__ == "__main__":
    if sys.argv[1] == "prepare":
        prepare(sys.argv[2], Path(sys.argv[3]).resolve())
    elif sys.argv[1] == "tutorial":
        tutorial(*sys.argv[2:])
    elif sys.argv[1] == "serve":
        serve(sys.argv[2])
    elif sys.argv[1] == "verify":
        verify(Path(sys.argv[2]), *sys.argv[3:4])
    else:
        run(*sys.argv[1:])
