# SPDX-License-Identifier: MIT
"""An annotation tool's picks on a large exploded assembly view answer at
once on the reporter's design (mitcad#4888, cloud report #1907; never
committed).

The reporter's design is in `cloud-1907/` under MITCAD_MITCAD_REPORTED, the
report's archive (content id `64383fc4`, the first 8 hex digits of its
SHA-256) holding the design (content id `e15ae02d`), read from the archive
into the work folder. Its drawing D4's Sheet1 has an exploded base view
(view 1) of an assembly of 70 bodies, imported fasteners with modelled
threads and bearings of several bodies among them, and a second base view.
Each pick of the Balloon tool there froze the window for 7 to 33 s: every
`drawing_pick` worked out all the view's candidates again and projected the
whole view again with its hidden and tangent lines.

With `mitcad-cli mcp` on a copy of the design and the drawing trace on:

- the sheet is drawn (`drawing`) and its corners found (`drawing_corners`);
- its picks are prepared as an annotation tool's job does
  (`drawing_pick` with `prepare`): at least one view;
- at up to six corners of view 1 spread over the view, the Balloon tool's
  hover (`type` `balloon` with `outline`) and click (`type` `balloon`) and
  the Dimension tool's Auto's hover (no type, `outline`) are asked twice
  each: each answer picks something, the second is the first's, the first
  answers within the hang watchdog's 5 s and the second well under a second
  (PICK_LIMIT);
- no pick projects all the view's bodies again (the trace's `project <n>
  bodies` lines while the picks were asked name fewer bodies than the view
  shows).

Each answer's time and the trace's pick lines are printed, so that the log
shows where a slow pick's time went: the phases of the first hover at each
corner, which projects the hidden and tangent lines near it (mitcad#5262),
and the slowest first pick; and where the time of the view's
candidates went when `drawing_corners` worked them out (mitcad#5041: each
kind of work over all bodies and the slowest bodies, and of a curved face
whose outline took long, the time of the kernel's contour search and the
edges made from it). Skipped when the
folder or the design is not there.

  python3 drawing-pick-reuse-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import queue
import re
import subprocess
import sys
import threading
import time
import zipfile

import test_time_scale

FOLDER = "cloud-1907"
ARCHIVE = "64383fc4"  # the report's archive
DESIGN = "e15ae02d"  # the design in it
SKIP = "drawing pick reuse reported: skipped"
DRAWING = "D4"
VIEW = 1
CORNERS = 6
TIMEOUT = test_time_scale.limit(900)
PROTOCOL = "2025-11-25"
# Seconds: a first pick at a place within the hang watchdog's time, a pick
# asked again well under a second, both times MITCAD_TEST_TIME_SCALE
# (checked with test_time_scale.within; mitcad#2683): the run here has no
# watchdog, the 5 s is the measure of a pick that is not slow, and on a
# slower machine the first hover took 8.4 s with nothing else wrong.
FIRST_LIMIT = 5.0
PICK_LIMIT = 1.0

PROJECT = re.compile(r"drawing-trace: project (\d+) bodies")
# A view's candidates worked out, and where that time went (mitcad#5041):
# its phases, the kernel's silhouettes of each slow body by kind, and each
# slow curved face's contour search with its edges.
BUILD = re.compile(
    r"drawing-trace: (picks(' build| of a view)|silhouettes of a body|a curved face's outline)"
)


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_design():
    """The design's text, from the folder or the report's archive; None to
    skip."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not os.path.isfile(path):
            continue
        with open(path, "rb") as f:
            data = f.read()
        if name.endswith(".mitcad") and content_id(data) == DESIGN:
            return data
        if name.endswith(".zip") and content_id(data) == ARCHIVE:
            # Only the design is read out of the archive: nothing is
            # unpacked by the names it gives.
            with zipfile.ZipFile(path) as archive:
                for member in archive.namelist():
                    if member.endswith(".mitcad"):
                        inner = archive.read(member)
                        if content_id(inner) == DESIGN:
                            return inner
    print(f"{SKIP} (no design {DESIGN} in {folder})")
    return None


class Session:
    """mitcad-cli mcp over stdin and stdout, a reader thread for timeouts;
    its standard error (the drawing trace) in a file."""

    def __init__(self, cli, workspace):
        self.stderr_path = os.path.join(workspace, "mcp-stderr.txt")
        self.stderr = open(self.stderr_path, "wb")
        env = dict(os.environ, MITCAD_DRAWING_TRACE="1")
        self.process = subprocess.Popen([cli, "mcp", "--workspace", workspace],
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=self.stderr, env=env)
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self.read, daemon=True).start()
        self.request("initialize", {"protocolVersion": PROTOCOL, "capabilities": {},
                                    "clientInfo": {"name": "mitcad-drawing-pick-reuse-test",
                                                   "version": "1"}})
        self.notify("notifications/initialized")

    def read(self):
        while True:
            line = self.process.stdout.readline()
            self.messages.put(line)
            if not line:
                return

    def request(self, method, params):
        self.next_id += 1
        message = {"jsonrpc": "2.0", "id": self.next_id, "method": method, "params": params}
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()
        try:
            line = self.messages.get(timeout=TIMEOUT)
        except queue.Empty:
            fail(f"{method} timed out")
        if not line:
            fail(f"mitcad-cli mcp ended at {method} {json.dumps(params)[:300]}")
        response = json.loads(line)
        if response.get("id") != self.next_id or "error" in response:
            fail(f"{method}: {response}")
        return response["result"]

    def notify(self, method):
        message = {"jsonrpc": "2.0", "method": method}
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()

    def tool(self, name, arguments):
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        if result.get("isError"):
            fail(f"{name} {json.dumps(arguments)[:600]}: {result.get('structuredContent')}")
        return result.get("structuredContent", {})

    def trace(self):
        """The drawing trace so far."""
        self.stderr.flush()
        with open(self.stderr_path, encoding="utf-8", errors="replace") as f:
            return f.read()

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


def native(value):
    return json.loads(value) if isinstance(value, str) else value


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    data = find_design()
    if data is None:
        return
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    with open(os.path.join(work, "design.mitcad"), "wb") as f:
        f.write(data)
    session = Session(args.cli, work)
    document = session.tool("document_open", {"path": "design.mitcad"})["document"]

    def query(request):
        started = time.monotonic()
        answer = native(session.tool("model_query", {"document": document,
                                                     "query": request})["result"])
        return answer, time.monotonic() - started

    sheet, seconds = query({"query": "drawing", "drawing": DRAWING})
    print(f"time the sheet drawn: {seconds:.1f} s")
    views = sheet["sheets"][0]["views"]
    view = next((v for v in views if v.get("id") == VIEW), None)
    check(view is not None, f"no view {VIEW} on {DRAWING}'s sheet: {[v.get('id') for v in views]}")
    corners, seconds = query({"query": "drawing_corners", "drawing": DRAWING})
    print(f"time the corners found: {seconds:.1f} s")
    # The views' candidates are worked out here, as a click finds them: where
    # that time went (mitcad#5041), each kind of work and the slowest bodies.
    print("\n".join(line for line in session.trace().splitlines() if BUILD.match(line)))
    points = next((v["points"] for v in corners["views"] if v["view"] == VIEW), [])
    check(len(points) > 0, f"view {VIEW} shows no corners: {json.dumps(corners)[:600]}")
    # Spread over the view: every so many of its corners.
    step = max(1, len(points) // CORNERS)
    places = points[::step][:CORNERS]

    prepared, seconds = query({"query": "drawing_pick", "drawing": DRAWING, "prepare": True})
    print(f"time the picks prepared: {seconds:.1f} s ({prepared})")
    check(prepared.get("prepared", 0) >= 1, f"no view's picks prepared: {prepared}")

    before = len(session.trace())
    asked = [
        ("the Balloon tool's hover", {"type": "balloon", "outline": True}),
        ("the Balloon tool's click", {"type": "balloon"}),
        ("the Dimension tool's Auto's hover", {"outline": True}),
    ]
    slowest = 0.0
    slowest_first = (0.0, None)
    for at in places:
        for i, (what, wanted) in enumerate(asked):
            request = dict({"query": "drawing_pick", "drawing": DRAWING, "view": VIEW, "at": at},
                           **wanted)
            started = len(session.trace())
            first, first_time = query(request)
            first_trace = [line for line in session.trace()[started:].splitlines()
                           if line.startswith("drawing-trace:")]
            again, again_time = query(request)
            print(f"time {what} at {at[0]:.1f},{at[1]:.1f}: {first_time * 1e3:.0f} ms, "
                  f"again {again_time * 1e3:.0f} ms")
            if i == 0:
                # The first hover at a place, where the hidden and tangent
                # lines near it are projected (mitcad#5262): its phases.
                print("\n".join(f"  {line}" for line in first_trace))
            if first_time > slowest_first[0]:
                slowest_first = (first_time, f"{what} at {at[0]:.1f},{at[1]:.1f}")
            slowest = max(slowest, again_time)
            if first_time >= test_time_scale.limit(FIRST_LIMIT) or again_time >= test_time_scale.limit(PICK_LIMIT):
                # Where the time went, before the failure below.
                lines = session.trace()[before:].splitlines()
                print("\n".join(line for line in lines[-12:] if line.startswith("drawing-trace:")))
            check(first.get("pick") is not None, f"{what} at {at} picks nothing: {first}")
            check(again == first, f"{what} at {at} answers otherwise when asked again:\n"
                                  f"{json.dumps(first)[:800]}\n{json.dumps(again)[:800]}")
            check(test_time_scale.within(first_time, FIRST_LIMIT, f"{what} at {at}"),
                  f"{what} at {at} was not within the hang watchdog's time")
            check(test_time_scale.within(again_time, PICK_LIMIT, f"{what} at {at} asked again"),
                  f"{what} at {at} asked again was not quick")
    trace = session.trace()[before:]
    picks = [line for line in trace.splitlines() if line.startswith("drawing-trace: pick")]
    print("\n".join(picks[-40:]))
    bodies = 0
    for line in trace.splitlines():
        found = re.search(r"picks of a view of (\d+) bodies", line)
        if found:
            bodies = max(bodies, int(found.group(1)))
    projected = [int(n) for n in PROJECT.findall(trace)]
    check(bodies > 0, "the trace names no view's picks")
    check(all(n < bodies for n in projected),
          f"a pick projected all {bodies} bodies of the view again: {projected}")
    print(f"{len(places)} corners of view {VIEW}, {len(asked)} picks each: asked again at most "
          f"{slowest * 1e3:.0f} ms; projections while picking: {projected or 'none'}")
    print(f"the slowest first pick: {slowest_first[1]}, {slowest_first[0] * 1e3:.0f} ms")
    session.close()
    print("PASS: drawing picks reused on the reported design")


if __name__ == "__main__":
    main()
