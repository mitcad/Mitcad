# SPDX-License-Identifier: MIT
# check-all sources: app/webbrowser
"""Insert > Component from Web on a scaled display (mitcad#1654): the web
browser component's view at a scale of 1.65 (QT_SCALE_FACTOR, the hidden
Xvfb display), on a page of the test's own HTTP server: a green page with a
red button.

1. The page fills the view and the button is where the page puts it, on the
   screen; a real click at the button's place clicks it (the page goes on to
   its next page).
2. After the screen is announced again at the same scale (the view's
   screenChanged, called by hand; CEF is asked for the screen's information
   again), the same. A change of the scale itself, and Qt's events that call
   screenChanged then, are not tried here: the display has one scale for the
   whole run.
3. The window resized in quick steps, larger and smaller with the view's
   shape kept, as a user's drag does (mitcad#1716): every frame is drawn at
   the scale it was painted with, the scale the view gave CEF with the
   frame's size, never stretched by another (the view's log line for each
   frame: "..., painted at scale 1.65 for 960x540"). CEF still delivers
   frames of the earlier size while the window grows; the view once drew
   such a frame of the view's shape stretched to fill it, so the page
   alternated between two scales.

The places are read from the screen (xwd), and the clicks are X input
(xdotool), as a user's. CEF paints its windowless frames at a scale of 1
whatever the view tells it (156.0.27 and .28); the view marked them with its
own scale once, so that the page filled only 1/1.65 of the view at its top
left while clicks landed where the page would have been at full size.

With --device-scale (the registered test), the frames must also be of the
view's physical pixels (the frame's pixel size the view's size times the
scale, sharp; mitcad#1657): the view gives CEF its size in physical pixels
and sets the page's zoom to the scale, so the page is laid out at the same
CSS size (the button's place and size above check that) and painted into
every pixel. --scale picks another scale (2: an integer one).

Usage: ui-component-web-scale-test.py [--device-scale] [--scale S] <app> <output folder> <the built web browser component> [<Qt's bin>]
Runs on its own hidden X display (cmake/SelectionUiTests.cmake, its prefix: xvfb-run).
"""
import importlib.util
import os
from pathlib import Path
import re
import shutil
import subprocess
import sys
import tempfile
import threading
import time

from ui_own_folders import keep_session_logs

SCALE = 1.65  # --scale


def scale_text():
    """The scale as the log writes it ("1.65")."""
    return "%.2f" % SCALE
# The button on the page, in the page's (CSS) pixels.
BUTTON = (120, 80, 160, 90)
TOOLS = Path(__file__).resolve().parent


def load(name, file):
    spec = importlib.util.spec_from_file_location(name, TOOLS / file)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


web = load("component_web_test", "ui-component-web-test.py")
xwd = load("xwd2png", "xwd2png.py")


def page(next_page):
    left, top, width, height = BUTTON
    return ("<!doctype html><html><head><meta charset=\"utf-8\"><title>Scale</title></head>"
            "<body style=\"margin:0;background:#00c000;height:100vh;overflow:hidden\">"
            "<button id=\"go\" style=\"position:absolute;left:%dpx;top:%dpx;width:%dpx;height:%dpx;"
            "border:0;margin:0;padding:0;background:#e00000\" onclick=\"location.href='%s'\"></button>"
            "</body></html>\n" % (left, top, width, height, next_page))


def workflow(port, directory):
    host = "http://127\\.0\\.0\\.1:%d" % port
    scale = scale_text().replace(".", "\\.")
    frame = ("^Component browser frame: [0-9]+x[0-9]+ px at scale [0-9.]+ for a view of [0-9]+x[0-9]+ at scale %s, "
             "painted at scale [0-9.]+ for [0-9]+x[0-9]+$" % scale)
    lines = [
        "wait-idle",
        "command insert.component_web",
        "focus-dialog '^Component from Web$'",
        "expect-log '^Component browser load end data:' 60",
        "focus-widget componentBrowserAddress",
        "type http://127.0.0.1:%d/page1.html" % port,
        "key Return",
        "expect-log '^Component browser page: %s/page1\\.html' 60" % host,
        # 1. The view at the scale (the start page's frame already).
        "expect-ever '%s' 30" % frame,
        "expect-file '%s' 120" % (directory / "phase1.done"),
        "expect-log '^Component browser navigates to %s/page2\\.html' 30" % host,
        "expect-log '^Component browser page: %s/page2\\.html' 60" % host,
        # 2. The screen announced again, at the same scale.
        "mark",
        "invoke-widget componentBrowserView screenChanged",
        "expect-log '^Component browser scale: %s$' 10" % scale,
        "expect-file '%s' 120" % (directory / "phase2.done"),
        "expect-log '^Component browser navigates to %s/page3\\.html' 30" % host,
        "expect-log '^Component browser page: %s/page3\\.html' 60" % host,
        # 3. The window resized in steps (mitcad#1716).
        "expect-file '%s' 180" % (directory / "phase3.done"),
        "quit",
    ]
    return "\n".join(lines) + "\n"


def wait_log(log_path, pattern, after, timeout):
    """The number of the first line after `after` lines that contains
    `pattern`."""
    end = time.time() + timeout
    while time.time() < end:
        lines = log_path.read_text(encoding="utf-8", errors="replace").splitlines()
        for number in range(after, len(lines)):
            if pattern in lines[number]:
                return number
        time.sleep(0.2)
    raise RuntimeError("no '%s' in %s" % (pattern, log_path.name))


def color_box(rows, test, x0, y0, x1, y1):
    """The bounding box (x0, y0, x1, y1) of the pixels `test` accepts in a
    rectangle of the screen, or None."""
    found = None
    for y in range(y0, y1):
        row = rows[y]
        for x in range(x0, x1):
            if test(row[3 * x], row[3 * x + 1], row[3 * x + 2]):
                found = ((x, y, x + 1, y + 1) if found is None else
                         (min(found[0], x), found[1], max(found[2], x + 1), y + 1))
    return found


def boxes(rows, width, height):
    """The page's green on the screen, and the button's red in it (the
    window's own red, the address field's clear button, is outside)."""
    page = color_box(rows, lambda r, g, b: g > 150 and r < 80 and b < 80, 0, 0, width, height)
    if page is None:
        return None, None
    return page, color_box(rows, lambda r, g, b: r > 170 and g < 80 and b < 80, *page)


def near(actual, expected, what, slack=3):
    if abs(actual - expected) > slack:
        raise RuntimeError("%s is %s px on the screen, expected %.1f" % (what, actual, expected))


def last_frame(log_path):
    """The last frame's scale and the view's size in logical pixels, from
    "Component browser frame: 1584x891 px at scale 1.65 for a view of 960x540
    at scale 1.65"."""
    lines = [line for line in log_path.read_text(encoding="utf-8", errors="replace").splitlines()
             if line.startswith("Component browser frame: ")]
    if not lines:
        raise RuntimeError("no frame logged")
    words = lines[-1].split()
    size = words[words.index("view") + 2]
    return float(words[words.index("px") + 3]), tuple(int(v) for v in size.split("x"))


# A frame's log line (CefView::painted, mitcad#1716): its pixels, the scale it
# is drawn at, the view's size and scale, and the scale and view size CEF was
# given with the frame's size.
FRAME = re.compile(r"^Component browser frame: (\d+)x(\d+) px at scale ([0-9.]+) for a view of (\d+)x(\d+) "
                   r"at scale ([0-9.]+), painted (?:at scale ([0-9.]+) for (\d+)x(\d+)|at an unknown scale)$")


def frames(log_path, after):
    """The frames' log lines after the first `after` lines of the log."""
    lines = log_path.read_text(encoding="utf-8", errors="replace").splitlines()[after:]
    return [line for line in lines if line.startswith("Component browser frame: ")]


def window_of(title):
    """The X window of a visible top-level window by its title, and its size
    in the screen's pixels."""
    end = time.time() + 20
    while time.time() < end:
        found = subprocess.run(["xdotool", "search", "--onlyvisible", "--name", title],
                               capture_output=True, text=True).stdout.split()
        if found:
            geometry = subprocess.run(["xdotool", "getwindowgeometry", found[0]], capture_output=True,
                                      text=True, check=True).stdout
            size = re.search(r"Geometry: (\d+)x(\d+)", geometry)
            if size:
                return found[0], int(size.group(1)), int(size.group(2))
        time.sleep(0.2)
    raise RuntimeError("no window '%s' on the screen" % title)


def resize_in_steps(log_path):
    """3. The window resized in quick steps with the view's shape kept (a
    frame of the earlier size then has the view's shape, which the view once
    stretched to fill it), then every frame since checked: drawn at the scale
    it was painted with, that scale the display's, its pixels the view size
    CEF was given times it."""
    window, width, height = window_of("^Component from Web$")
    _, view = last_frame(log_path)
    # The window's own parts around the view, in the screen's pixels.
    around = (width - round(view[0] * SCALE), height - round(view[1] * SCALE))
    start = len(log_path.read_text(encoding="utf-8", errors="replace").splitlines())
    sizes = []
    for factor in (1.06, 1.12, 1.18, 1.24, 1.18, 1.10, 1.02, 0.94, 0.88, 0.94, 1.0):
        logical = (round(view[0] * factor), round(view[1] * factor))
        sizes.append(logical)
        subprocess.run(["xdotool", "windowsize", window, str(round(logical[0] * SCALE) + around[0]),
                        str(round(logical[1] * SCALE) + around[1])], check=True)
        time.sleep(0.08)
    # The last size's frame, then a moment for any late ones.
    end = time.time() + 30
    while time.time() < end:
        last = frames(log_path, start)
        match = FRAME.match(last[-1]) if last else None
        # The newest frame painted for the view's own (last) size.
        if match and match.group(7) and match.group(8, 9) == match.group(4, 5):
            break
        time.sleep(0.2)
    time.sleep(1.5)
    seen = frames(log_path, start)
    drawn = set()
    for line in seen:
        match = FRAME.match(line)
        if not match:
            raise RuntimeError("phase 3: a frame of an unknown scale or an unreadable line: %s" % line)
        pixels = (int(match.group(1)), int(match.group(2)))
        scale, painted = float(match.group(3)), float(match.group(7))
        asked = (int(match.group(8)), int(match.group(9)))
        if abs(scale - painted) > 0.005:
            raise RuntimeError("phase 3: a frame painted at scale %.2f was drawn at %.2f: %s" % (painted, scale, line))
        if abs(painted - SCALE) > 0.005:
            raise RuntimeError("phase 3: a frame painted at scale %.2f, not the display's %.2f: %s"
                               % (painted, SCALE, line))
        for axis in (0, 1):
            if abs(pixels[axis] - asked[axis] * painted) > 1.5:
                raise RuntimeError("phase 3: a frame's pixels are not the view size CEF was given times its "
                                   "scale: %s" % line)
        drawn.add(pixels)
    if len(drawn) < 3:
        raise RuntimeError("phase 3: %d frame size(s) while the window was resized to %d sizes (%s)"
                           % (len(drawn), len(sizes), log_path.name))
    print("ok   phase 3: %d frames of %d sizes while the window was resized in %d steps, each drawn at the "
          "scale %.2f it was painted with" % (len(seen), len(drawn), len(sizes), SCALE))


def check_and_click(work, directory, log_path, phase, device_scale):
    """The page fills the view and the button is where the page puts it,
    on the screen; then a click there. The screen's picture goes to
    `directory` when they are not."""
    dump = work / ("phase%d.xwd" % phase)
    last = ""
    for _ in range(20):
        with dump.open("wb") as out:
            subprocess.run(["xwd", "-root", "-silent"], stdout=out, check=True)
        width, height, rows = xwd.read_xwd(str(dump))
        page_box, button_box = boxes(rows, width, height)
        scale, view = last_frame(log_path)
        if device_scale and abs(scale - SCALE) > 0.02:
            last = "CEF painted its frame at a scale of %.2f, not the view's %.2f" % (scale, SCALE)
        elif page_box and button_box:
            gx0, gy0, gx1, gy1 = page_box
            try:
                near(gx1 - gx0, view[0] * SCALE, "the page's width")
                near(gy1 - gy0, view[1] * SCALE, "the page's height")
                left, top, bw, bh = BUTTON
                near(button_box[0] - gx0, left * SCALE, "the button's left")
                near(button_box[1] - gy0, top * SCALE, "the button's top")
                near(button_box[2] - button_box[0], bw * SCALE, "the button's width")
                near(button_box[3] - button_box[1], bh * SCALE, "the button's height")
            except RuntimeError as error:
                last = str(error)
            else:
                x = (button_box[0] + button_box[2]) // 2
                y = (button_box[1] + button_box[3]) // 2
                subprocess.run(["xdotool", "mousemove", str(x), str(y), "click", "1"], check=True)
                print("ok   phase %d: CEF at scale %.2f, the page fills the view (%dx%d px on the screen for %dx%d), "
                      "the button at (%d, %d) clicked" % (phase, scale, gx1 - gx0, gy1 - gy0, view[0], view[1], x, y))
                return
        else:
            last = "no green page and red button on the screen"
        time.sleep(0.5)
    xwd.write_png(str(directory / ("phase%d.png" % phase)), width, height, rows)
    raise RuntimeError("phase %d: %s (the screen: %s)" % (phase, last, directory / ("phase%d.png" % phase)))


def run_in(work, app, directory, component, qt_bin, device_scale):
    """The run with its files in `work`; a failure's pictures go to
    `directory`, where run() leaves the logs."""
    site = work / "site"
    site.mkdir()
    for name, following in (("page1.html", "page2.html"), ("page2.html", "page3.html"),
                            ("page3.html", "page3.html")):
        (site / name).write_text(page(following), encoding="utf-8")
    server = web.start_server(work)
    port = server.server_address[1]
    failure = []
    try:
        script = work / "scale.mitcad-ui"
        script.write_text(workflow(port, work), encoding="utf-8")
        environment = web.environment_for(work, work, qt_bin, component)
        environment.update(MITCAD_TEST_INPUT=str(script), QT_SCALE_FACTOR=str(SCALE))
        log_path = work / "scale.log"
        with log_path.open("wb") as log:
            app_run = subprocess.Popen([app, "--ui=qt", "--no-native-dialogs", "--no-recovery", "--no-mcp"],
                                       env=environment, stdout=log, stderr=subprocess.STDOUT)

            def outside():
                try:
                    wait_log(log_path, "Component browser page: http://127.0.0.1:%d/page1.html" % port, 0, 120)
                    check_and_click(work, directory, log_path, 1, device_scale)
                    (work / "phase1.done").touch()
                    page2 = wait_log(log_path, "Component browser page: http://127.0.0.1:%d/page2.html" % port,
                                     0, 120)
                    wait_log(log_path, "Component browser scale: " + scale_text(), page2, 60)
                    check_and_click(work, directory, log_path, 2, device_scale)
                    (work / "phase2.done").touch()
                    wait_log(log_path, "Component browser page: http://127.0.0.1:%d/page3.html" % port, 0, 120)
                    resize_in_steps(log_path)
                    (work / "phase3.done").touch()
                except Exception as error:  # reported after the run
                    failure.append(str(error))
                    app_run.kill()

            helper = threading.Thread(target=outside, daemon=True)
            helper.start()
            try:
                app_run.wait(timeout=360)
            except subprocess.TimeoutExpired:
                app_run.kill()
                failure.append("the app did not end")
            helper.join(5)
        text = log_path.read_text(encoding="utf-8", errors="replace")
        if (failure or app_run.returncode or any(line.startswith("TestDriver: FAIL") for line in text.splitlines())
                or "TestDriver: quit" not in text):
            raise RuntimeError("Component from Web at scale %s failed: %s (%s)"
                               % (scale_text(), "; ".join(failure) or "see the log", directory / log_path.name))
    finally:
        server.shutdown()


def run(app, directory, component, qt_bin=None, device_scale=False):
    directory = Path(directory).resolve()
    directory.mkdir(parents=True, exist_ok=True)
    # What the run leaves in the output folder: no earlier run's.
    kept = ("scale.log", "server.log")
    for name in kept:
        (directory / name).unlink(missing_ok=True)
    # The files the run works with (the browsing profile, the settings, the
    # log it reads five times a second, the screen dumps) are in the test's
    # own temporary folder, on the host that runs it
    # (tools/testrun/README.md "Temporary folders"), not in the build folder,
    # which the hosts of a check share: with the file server busy the test
    # waited for it, up to 142 s with 11 s of CPU time (mitcad#7570). New for
    # each run, so the profile holds no lock of another host's (mitcad#2876).
    # Without a TMPDIR (a run by hand) the output folder.
    with tempfile.TemporaryDirectory(prefix="web-scale-", dir=os.environ.get("TMPDIR") or directory,
                                     ignore_cleanup_errors=True) as temporary:
        work = Path(temporary)
        try:
            run_in(work, app, directory, component, qt_bin, device_scale)
        finally:
            for name in kept:
                if (work / name).exists():
                    shutil.copyfile(work / name, directory / name)
            keep_session_logs(work, directory)
    print("PASS: Component from Web at scale %s: the page fills the view%s and a click at the button's place on "
          "the screen clicks it, also after the screen is announced again; while the window is resized, every "
          "frame is drawn at the scale it was painted with"
          % (scale_text(), " at the view's physical pixels" if device_scale else ""))


if __name__ == "__main__":
    arguments = sys.argv[1:]
    device_scale = "--device-scale" in arguments
    arguments = [argument for argument in arguments if argument != "--device-scale"]
    if "--scale" in arguments:
        at = arguments.index("--scale")
        SCALE = float(arguments[at + 1])
        del arguments[at:at + 2]
    if len(arguments) < 3:
        raise SystemExit(__doc__)
    run(*arguments[:4], device_scale=device_scale)
