# SPDX-License-Identifier: MIT
"""A Base View of a reported stairs design (mitcad#3296, GitHub
mitcad/Mitcad#658; never committed).

The reporter's design is in `github-658-base-view-crash/` under
MITCAD_MITCAD_REPORTED, found by its content id (the first 8 hex digits of
its SHA-256) and copied into the work folder. It is a staircase in
millimetres: two components (the stairs and a step, the step's occurrence
hidden and its body moved into the stairs), about 150 bodies (channel
stringers, landings, a step of welded bars copied along the flight, two
handrail pipes), and an empty drawing (Drawing1, one A1 sheet, the ISO
template, first-angle). Placing a Base View of it with the Base View tool's
settings (the design, Front, the scale fitting the sheet, no hidden or
tangent edges, not shaded) was reported to end the application a few
seconds after the view started. The cause: on the quick path the polygonal
hidden-line removal wrote a face's triangle sides past the room it set
aside for them, over the face's nodes, and crashed on one (on Linux the
placement was refused with "drawing view: SIGSEGV ..."); port patch 3296
fixes it.

The commands the application sends are run with one `mitcad-cli run` on a
copy of the design, for two drawings in turn:

- the reporter's Drawing1: the Base View clicked in the middle of its sheet;
- a drawing made with Create Drawing of the stairs' component (ISO, A3), its
  Base View clicked in the middle of that sheet.

Each drawing is then written as SVG by `export_drawing` in the same run, as
the application exports it. The run must end normally (a crash, a signal, a
run past TIMEOUT or an exit without the saved design fails the test, said so
in words with the drawing trace's last lines, which show the drawing and the
step it got to: with `MITCAD_DRAWING_TRACE=phases` a line per phase of each
projection; a fault in the kernel, which OCCT's handlers turn into the error
`drawing view: SIGSEGV …`, is run again under gdb where gdb is there and its
stack printed) and give each drawing a view: the saved drawing holds view 1,
a base view along -y with a scale. By the run's trace every projection of
the drawing's view projects bodies and none fails, and the Front view's
group in its SVG draws lines.

The run prints its time and the features that took a second or more: opening
the design rebuilds its 234 features, and that is most of the test, so it is
opened once (mitcad#6506: joining the rings of the steps' round rods one by
one made it three times as long).

Skipped when the folder or the design is not there.

  python3 drawing-base-view-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import re
import shutil
import signal
import subprocess
import sys
import time

import reported_designs
import test_time_scale

DESIGN = "15cde325"  # the reporter's design
FOLDER = "github-658-base-view-crash"
SKIP = "drawing base view reported: skipped"
# The run, and one more under gdb after a fault, seconds each (the ctest's
# TIMEOUT is longer than both).
TIMEOUT = test_time_scale.limit(900)

# The Base View tool's settings, as the application sends them (DrawingTools.cpp
# baseView): the design (no subject), Front, the scale fitting the sheet (no
# scale), no hidden or tangent edges, not shaded.
STYLE = {"hidden_lines": False, "tangent_edges": False, "shaded": False}

COMPONENT_DRAWING = "Component Drawing"

PROJECT = re.compile(r"drawing-trace: project (\d+) bodies (\w+)")
# A sheet's views worked out: the projections traced before it, since the
# line before of its kind, are that drawing's.
SHEET_VIEWS = re.compile(r"drawing-trace: views of sheet \d+ of (.*?): \d+ views, ")


def content_id(path):
    with open(path, "rb") as f:
        return hashlib.sha256(f.read()).hexdigest()[:8]


def find_design():
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if name.endswith(".mitcad") and content_id(path) == DESIGN:
            return path
    print(f"{SKIP} (no design {DESIGN} in {folder})")
    return None


def clipped(text):
    """A long output's start and end."""
    if len(text) <= 3000:
        return text
    return f"{text[:1500]}\n[...]\n{text[-1500:]}"


def traced(text):
    """The drawing trace's lines of an output (where a placement got to:
    each projection that finished, the command's phases), the last 40."""
    lines = [line[:400] for line in text.splitlines() if line.startswith("drawing-trace:")]
    return "\n".join(lines[-40:])


FAULT = re.compile(r"SIGSEGV|SIGBUS|SIGILL|SIGFPE|ACCESS_VIOLATION|access violation")


def backtrace(command, env):
    """The stack where the command faults, run again under gdb when it is
    there (not on Windows): its lines from the signal on, or an empty text.
    gdb stops at the fault before OCCT's handlers turn it into an error."""
    gdb = shutil.which("gdb")
    if gdb is None or os.name == "nt":
        return ""
    try:
        r = subprocess.run([gdb, "-batch", "-nx", "-ex", "set pagination off", "-ex", "set print thread-events off",
                            "-ex", "handle SIGSEGV SIGBUS SIGILL SIGFPE stop print", "-ex", "run", "-ex", "bt 40",
                            "--args"] + command, capture_output=True, text=True, env=env, timeout=TIMEOUT)
    except subprocess.TimeoutExpired:
        return "(gdb did not end within the time limit)"
    lines = r.stdout.splitlines()
    start = next((i for i, line in enumerate(lines) if "received signal" in line), None)
    if start is None:
        return "(the command did not fault under gdb)"
    return "\n".join(line[:300] for line in lines[start:start + 50])


def ended(what, r, command=None, env=None):
    """Fails with a sentence when the process did not end normally: its
    output's start and end, the drawing trace's lines, so that the log
    shows the step that ended it, and for a fault in the kernel (`command`
    given) the stack where it faults."""
    if r.returncode == 0:
        return
    if r.returncode < 0:
        try:
            name = signal.Signals(-r.returncode).name
        except ValueError:
            name = f"signal {-r.returncode}"
        how = f"crashed ({name})"
    else:
        how = f"failed ({r.returncode})"
    trace = traced(r.stderr)
    stack = ""
    if command is not None and (r.returncode < 0 or FAULT.search(r.stdout + r.stderr)):
        stack = backtrace(command, env)
    sys.exit(f"{what} {how}:\n{clipped(r.stdout)}{clipped(r.stderr)}"
             + (f"\nthe drawing trace's last lines:\n{trace}" if trace else "")
             + (f"\nwhere it faults (gdb):\n{stack}" if stack else ""))


def run(what, command, env):
    """Runs a command to its end, TIMEOUT seconds at most: a hang fails in
    words with the drawing trace it printed."""
    started = time.monotonic()
    try:
        done = subprocess.run(command, capture_output=True, text=True, env=dict(env, MITCAD_LOG_TIMING="1"),
                              timeout=TIMEOUT)
        # Where the test's time goes, in every check's log (mitcad#4858),
        # with the slow features (mitcad#6506).
        reported_designs.print_times(what, time.monotonic() - started, done.stderr)
        done.stderr = reported_designs.untimed(done.stderr)
        return done
    except subprocess.TimeoutExpired as e:
        err = e.stderr or ""
        if isinstance(err, bytes):
            err = err.decode("utf-8", "replace")
        trace = traced(err)
        sys.exit(f"{what} did not end within {TIMEOUT} s"
                 + (f"; the drawing trace's last lines:\n{trace}" if trace else ""))


def run_commands(cli, work, name, steps, opened):
    """Runs the command script on the opened design and saves it: the saved
    design and the run's trace."""
    script = os.path.join(work, name + ".json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    saved = os.path.join(work, name + ".mitcad")
    if os.path.exists(saved):
        os.replace(saved, saved + ".old")
    # The trace with a line per phase of each projection and a panic's
    # backtrace, for a placement that does not end normally (the reported
    # crash's step).
    env = dict(os.environ, MITCAD_DRAWING_TRACE="phases", RUST_BACKTRACE="1")
    command = [cli, "run", script, "--open", opened, "--save", saved]
    r = run(f"the commands of {name}", command, env)
    ended(f"the commands of {name}", r, command, env)
    if not os.path.isfile(saved):
        sys.exit(f"the commands of {name} ended without saving the design:\n{clipped(r.stdout)}{clipped(r.stderr)}")
    return saved, r.stderr


def projections_of(trace):
    """The projections the trace lists, (bodies, how), by the name of the
    drawing whose sheet's views they were made for."""
    made = {}
    waiting = []
    for line in trace.splitlines():
        project = PROJECT.match(line)
        if project:
            waiting.append(project.groups())
        views = SHEET_VIEWS.match(line)
        if views:
            made.setdefault(views.group(1), []).extend(waiting)
            waiting = []
    return made


def load(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def sheet_middle(drawing):
    """The middle of the drawing's first sheet, where the view is clicked."""
    sizes = {"A0": (1189.0, 841.0), "A1": (841.0, 594.0), "A2": (594.0, 420.0), "A3": (420.0, 297.0),
             "A4": (297.0, 210.0)}
    size = drawing["sheets"][0].get("size", "A3")
    if isinstance(size, dict):
        width, height = float(size["width"]), float(size["height"])
    else:
        width, height = sizes.get(size, sizes["A3"])
    return [round(width / 2.0, 1), round(height / 2.0, 1)]


def base_view(drawing, at):
    return {"cmd": "add_drawing_view", "drawing": drawing, "sheet": 0, "type": "base", "direction": "front",
            "at": at, "style": STYLE}


def svg_path(work, name):
    return os.path.abspath(os.path.join(work, name + ".svg"))


def export(work, name, drawing):
    """The step that writes the drawing as SVG, as the application does."""
    return {"cmd": "export_drawing", "path": svg_path(work, name), "drawing": drawing, "title": name}


def check_view(work, name, design, drawing_name, projections):
    """The placed view in the saved design, its projections and its exported
    sheet: the failures."""
    failures = []
    drawing = next((d for d in design.get("drawings", []) if d.get("name") == drawing_name), None)
    if drawing is None:
        return [f"{name}: the saved design has no {drawing_name}"]
    views = drawing["sheets"][0].get("views", [])
    view = next((v for v in views if v.get("id") == 1), None)
    if view is None:
        return [f"{name}: {drawing_name} holds no view 1 after the Base View"]
    if not (isinstance(view.get("scale"), (int, float)) and view["scale"] > 0):
        return [f"{name}: the base view has no scale: {view.get('scale')}"]
    if not projections:
        failures.append(f"{name}: the run traced no projection for {drawing_name}")
    for bodies, how in projections:
        if how == "failed":
            failures.append(f"{name}: a projection of the view failed ({bodies} bodies)")
        if int(bodies) == 0:
            failures.append(f"{name}: a projection of the view projected no bodies")
    svg = svg_path(work, name)
    with open(svg, encoding="utf-8") as f:
        text = f.read()
    start = text.find('id="view-front">')
    if start < 0:
        failures.append(f"{name}: the sheet has no Front view")
    else:
        group = text[start:text.find("</g>", start)]
        drawn = len(re.findall(r"<(?:line|path|polyline) ", group))
        print(f"     {name}: view 1 at 1:{1.0 / view['scale']:.4g}, {len(projections)} projections"
              f" of {projections[0][0] if projections else 0} bodies, {drawn} lines drawn")
        if drawn < 10:
            failures.append(f"{name}: the Front view draws {drawn} lines")
    return failures


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    found = find_design()
    if found is None:
        return 0
    os.makedirs(args.work, exist_ok=True)
    design = os.path.join(args.work, "design.mitcad")
    shutil.copyfile(found, design)
    stored = load(design)
    reporters = next(d for d in stored["drawings"] if d["name"] == "Drawing1")
    # The stairs' component: the occurrence shown in the root.
    shown = next(o for o in stored["occurrences"] if o.get("parent") == "C0" and o.get("visible", True))
    component = next(c["name"] for c in stored["components"] if c["uid"] == shown["component"])
    steps = [
        # The reporter's Drawing1: the Base View in the middle of its sheet.
        base_view("Drawing1", sheet_middle(reporters)),
        export(args.work, "reporter", "Drawing1"),
        # Create Drawing of the stairs' component, then its Base View in the
        # middle of the A3 sheet.
        {"cmd": "add_drawing", "component": component, "name": COMPONENT_DRAWING, "template": "iso", "size": "A3"},
        base_view(COMPONENT_DRAWING, [210.0, 148.5]),
        export(args.work, "component", COMPONENT_DRAWING),
    ]
    saved, trace = run_commands(args.cli, args.work, "both-drawings", steps, design)
    result = load(saved)
    projections = projections_of(trace)
    failures = []
    for name, drawing in (("reporter", "Drawing1"), ("component", COMPONENT_DRAWING)):
        failures += check_view(args.work, name, result, drawing, projections.get(drawing, []))

    if failures:
        print("\n".join(failures))
        return 1
    print("ok   the Base View of the reported stairs placed and drawn in both drawings")
    return 0


if __name__ == "__main__":
    sys.exit(main())
