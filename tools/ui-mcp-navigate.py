#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Live MCP's ui_navigate (mitcad#3226, follow-up of mitcad#3224) against a
running MitCad, through the actual bridge `mitcad-cli mcp --connect`.

Usage: ui-mcp-navigate.py --make-design <mitcad-cli> <folder>
       ui-mcp-navigate.py <mitcad-cli> <design.mitcad>

tools/ui-mcp-navigate-test.sh makes the design (a 20 mm cube at the origin and
a sketch on XY), opens it on Xvfb and runs this flow:
  - the live catalog lists ui_navigate; axes that are not six numbers from -1
    to 1 are refused;
  - a stream of ui_navigate calls (a turn about the view's up axis, about 50
    calls a second for a second, at least 10 calls) turns the view: each
    reply says it navigates and moves, also when a frame takes longer than
    the 100 ms timeout (the reply is sent before the frame, so the next
    call waits when it ends, mitcad#4717); then the calls stop: the view settles by itself (the same
    camera a little after the timeout and long after it), and the camera
    resource names the motion as this connection's, its notifications having
    come while it moved;
  - a second stream ended by all axes zero: the reply says it stopped, and
    the camera stays where that reply put it;
  - a ui_camera set during a stream ends it: the camera stays at the set pose;
  - in the sketch the rotation is locked as for a 3D mouse: a turn alone does
    not move the view (moving false, rotation_locked true), a pan does;
  - none of these calls changes the design or its undo history.
The shell script checks the log lines: the navigation ended for each reason,
and each motion ended as a 3D mouse's motion ends.
Only the standard library is used.
"""

import importlib.util
import json
import math
import os
from pathlib import Path
import subprocess
import sys
import time

HERE = Path(__file__).resolve().parent
_SPEC = importlib.util.spec_from_file_location("live", HERE / "ui-mcp-live.py")
LIVE = importlib.util.module_from_spec(_SPEC)
_SPEC.loader.exec_module(LIVE)
check = LIVE.check

TIMEOUT = 60
CAMERA_URI = "mitcad://camera"
# A turn about the view's up axis (rotation y), half a full deflection.
TURN = [0, 0, 0, 0, 0.5, 0]
# A pan to the right (translation x), half a full deflection.
PAN = [0.5, 0, 0, 0, 0, 0]
ZERO = [0, 0, 0, 0, 0, 0]


def design_script():
    """mitcad-cli run's commands: the cube and a sketch on XY (F2)."""
    return [
        {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
                                       "length": 20, "width": 20, "height": 20, "operation": "new_body"}},
        {"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0, -40]}, {"id": "p2", "type": "point", "at": [20, -40]},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}},
        {"cmd": "set_origin_visible", "visible": False},
    ]


def make_design(cli, folder):
    folder = Path(folder)
    script = folder / "navigate.json"
    design = folder / "navigate.mitcad"
    script.write_text(json.dumps(design_script()), encoding="utf-8")
    made = subprocess.run([cli, "run", str(script), "--save", str(design)], capture_output=True, timeout=TIMEOUT)
    check(made.returncode == 0 and design.exists(),
          "mitcad-cli: " + made.stdout.decode("utf-8", "replace") + made.stderr.decode("utf-8", "replace"))
    return design


def near3(a, b, tolerance):
    return a is not None and len(a) == 3 and all(abs(x - y) <= tolerance for x, y in zip(a, b))


def direction(camera):
    d = [t - e for e, t in zip(camera["eye"], camera["target"])]
    length = math.sqrt(sum(v * v for v in d))
    return [v / length for v in d]


def same_camera(a, b, tolerance=1e-6):
    """Whether two cameras (ui_camera's or a reply's compact one) are one pose:
    the target, the view direction, up and the height (an orthographic
    camera's eye may slide along its line)."""
    return (near3(a["target"], b["target"], tolerance) and near3(direction(a), direction(b), tolerance)
            and near3(a["up"], b["up"], tolerance) and abs(a["height"] - b["height"]) <= tolerance)


def angle(a, b):
    """Degrees between two cameras' view directions."""
    dot = sum(x * y for x, y in zip(direction(a), direction(b)))
    return math.degrees(math.acos(max(-1.0, min(1.0, dot))))


def camera_updates(bridge):
    return [note for note in bridge.notifications
            if note.get("method") == "notifications/resources/updated"
            and note.get("params", {}).get("uri") == CAMERA_URI]


def read_camera(bridge):
    text = bridge.request("resources/read", {"uri": CAMERA_URI})["result"]["contents"][0]["text"]
    return json.loads(text)


def quiet(bridge, seconds):
    """Lets the view draw and the notifications come for a while."""
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline:
        time.sleep(0.05)
        bridge.request("ping")


def history(bridge):
    """The undo history as ui_state gives it, and whether the design has
    unsaved changes."""
    state = bridge.tool("ui_state", {})
    return (state["undo_depth"], state["undo"], state["redo"]), state["modified"]


def look(bridge):
    """The cube from the front and above, orthographic (the projection stays
    as it is when a motion ends)."""
    camera = bridge.tool("ui_camera", {"eye": [10, -290, 110], "target": [10, 10, 10], "up": [0, 0, 1],
                                       "height": 80, "projection": "orthographic"})
    check(camera["changed"] is True and camera["camera"]["projection"] == "orthographic", "ui_camera: " + repr(camera))
    return camera["camera"]


def stream(bridge, axes, seconds, at_least=0):
    """ui_navigate calls with `axes` about 50 a second for `seconds`, and on
    until `at_least` calls were made (a software renderer's frames may take
    longer than the 20 ms between the calls, and the app takes a waiting
    call when its frame ends); the replies."""
    replies = []
    deadline = time.monotonic() + seconds
    while time.monotonic() < deadline or len(replies) < at_least:
        replies.append(bridge.tool("ui_navigate", {"axes": axes}))
        time.sleep(0.02)
    return replies


def unlike(replies, wanted):
    """The replies (their indexes) for which `wanted` does not hold."""
    return [(index, reply) for index, reply in enumerate(replies) if not wanted(reply)]


def check_refusals(bridge, say):
    for axes in ([0, 0, 0, 0, 0], [0, 0, 0, 0, 0, 2], [0, 0, 0, 0, "a", 0]):
        response = bridge.request("tools/call", {"name": "ui_navigate", "arguments": {"axes": axes}})
        refused = "error" in response or response["result"].get("isError", False)
        check(refused, "ui_navigate took axes " + repr(axes) + ": " + repr(response)[:2000])
    say("ok   ui_navigate refuses axes that are not six numbers from -1 to 1")


def check_stream_and_settle(bridge, say):
    start = look(bridge)
    bridge.request("resources/subscribe", {"uri": CAMERA_URI})
    quiet(bridge, 0.5)
    bridge.notifications.clear()
    began = time.monotonic()
    replies = stream(bridge, TURN, 1.0, at_least=10)
    took = time.monotonic() - began
    stalled = unlike(replies, lambda r: r["navigating"] is True and r["moving"] is True)
    check(not stalled, "of the stream's %d replies in %.2f s these did not navigate and move: %r"
          % (len(replies), took, stalled[:3]))
    wrong = unlike(replies, lambda r: r["timeout_ms"] == 100 and r["rotation_locked"] is False
                   and set(r["camera"]) == {"eye", "target", "up", "height", "projection"})
    check(not wrong, "of the stream's %d replies: %r" % (len(replies), wrong[:3]))
    stopped = time.monotonic()
    # The calls stopped: a little after the timeout the view keeps still.
    time.sleep(0.4)
    settled = bridge.tool("ui_camera", {})["camera"]
    quiet(bridge, 0.8)
    later = bridge.tool("ui_camera", {})["camera"]
    turned = angle(start, settled)
    check(turned > 5.0, "the stream did not turn the view: %.2f degrees" % turned)
    check(same_camera(settled, later),
          "the view did not settle after the calls stopped: %r, then %r" % (settled, later))
    check(time.monotonic() - stopped < 30, "the flow stalled")
    updates = len(camera_updates(bridge))
    resource = read_camera(bridge)
    check(updates > 0 and resource["cause"] == "mcp" and resource["own"] is True
          and resource["client"] == "mitcad-navigate" and same_camera(resource["camera"], later, 1e-6),
          "the camera resource after the stream: %d notifications, %r" % (updates, resource))
    say("ok   %d ui_navigate calls in %.2f s turned the view %.1f degrees; with the calls stopped it settled;"
        " %d camera notifications, the resource naming this connection" % (len(replies), took, turned, updates))
    bridge.request("resources/unsubscribe", {"uri": CAMERA_URI})


def check_zero_stops(bridge, say):
    look(bridge)
    stream(bridge, TURN, 0.5)
    stopped = bridge.tool("ui_navigate", {"axes": ZERO})
    check(stopped["navigating"] is False and stopped["moving"] is False, "all axes zero: " + repr(stopped))
    quiet(bridge, 0.5)
    after = bridge.tool("ui_camera", {})["camera"]
    check(same_camera(stopped["camera"], after),
          "the view moved after all axes zero: %r, then %r" % (stopped["camera"], after))
    say("ok   all axes zero stop the view at once: it stays where that reply put it")


def check_camera_set_ends(bridge, say):
    look(bridge)
    stream(bridge, TURN, 0.3)
    pose = {"eye": [10, 10, 1000], "target": [10, 10, 10], "up": [0, 1, 0], "height": 60}
    set_camera = bridge.tool("ui_camera", pose)["camera"]
    quiet(bridge, 0.5)
    after = bridge.tool("ui_camera", {})["camera"]
    check(same_camera(set_camera, after) and near3(direction(after), [0, 0, -1], 1e-9),
          "a camera set during the navigation: %r, then %r" % (set_camera, after))
    say("ok   a ui_camera set during the navigation ends it: the camera stays at the set pose")


def check_sketch_lock(bridge, say):
    edited = bridge.tool("ui_command", {"edit": "F2"})
    check(edited.get("mode") == "sketch", "the sketch did not open: " + repr(edited))
    # The view turns to the sketch's plane first.
    quiet(bridge, 1.5)
    before = bridge.tool("ui_camera", {})["camera"]
    held = stream(bridge, TURN, 0.3)
    check(all(r["navigating"] is True and r["moving"] is False and r["rotation_locked"] is True for r in held),
          "a turn in the sketch: " + repr(held[:3]))
    bridge.tool("ui_navigate", {"axes": ZERO})
    quiet(bridge, 0.3)
    still = bridge.tool("ui_camera", {})["camera"]
    check(same_camera(before, still), "a turn moved the sketch's view: %r, then %r" % (before, still))
    panned = stream(bridge, PAN, 0.5)
    check(all(r["moving"] is True for r in panned), "a pan in the sketch: " + repr(panned[:3]))
    bridge.tool("ui_navigate", {"axes": ZERO})
    quiet(bridge, 0.3)
    moved = bridge.tool("ui_camera", {})["camera"]
    check(not near3(before["target"], moved["target"], 1e-6) and angle(before, moved) < 1e-3,
          "the pan in the sketch: %r, then %r" % (before, moved))
    bridge.tool("ui_command", {"finish": "cancel"})
    check(bridge.tool("ui_state", {})["mode"] != "sketch", "the sketch was not left")
    say("ok   in the sketch the rotation is locked as for a 3D mouse: a turn holds still, a pan moves the view")


def check_pick_and_bounds(bridge, say):
    """ui_pick and ui_bounds on the cube, from straight above (mitcad#3224)."""
    camera = bridge.tool("ui_camera", {"eye": [10, 10, 1000], "target": [10, 10, 20], "up": [0, 1, 0],
                                       "height": 100, "projection": "orthographic"})["camera"]
    # 5 mm right of the middle and 5 mm up.
    known = [10 / camera["width"], 0.1]
    hit, miss = bridge.tool("ui_pick", {"at": [known, [-0.9, -0.9]]})["picks"]
    check(miss is None and hit is not None and near3(hit["point"], [15, 15, 20], 1e-6)
          and near3(hit["normal"], [0, 0, 1], 1e-9) and hit["uid"] == "F1.b0",
          "ui_pick at a known point and beside the cube: %r, %r" % (hit, miss))
    shown = bridge.tool("ui_bounds", {})
    check(shown["of"] == "shown" and near3(shown["bounds"]["min"], [0, 0, 0], 1e-6)
          and near3(shown["bounds"]["max"], [20, 20, 20], 1e-6), "ui_bounds of what is shown: " + repr(shown))
    say("ok   ui_pick hits (15, 15, 20) on the cube and nothing beside it; ui_bounds gives the cube's box")


def run_flow(bridge, say=print):
    tools = {tool["name"] for tool in bridge.request("tools/list")["result"]["tools"]}
    check("ui_navigate" in tools, "the live catalog: " + repr(sorted(tools)))
    before, modified = history(bridge)
    check_refusals(bridge, say)
    check_pick_and_bounds(bridge, say)
    check_stream_and_settle(bridge, say)
    check_zero_stops(bridge, say)
    check_camera_set_ends(bridge, say)
    check_sketch_lock(bridge, say)
    after, modified_after = history(bridge)
    check(after == before and modified_after == modified,
          "the calls changed the design or its history: %r, then %r (unsaved changes %r, then %r)"
          % (before, after, modified, modified_after))
    say("ok   the design and its undo history as they were (undo depth %d, unsaved changes %r)" % (before[0], modified))


def wait_design(bridge, design):
    deadline = time.monotonic() + TIMEOUT
    while True:
        listed = bridge.tool("document_list", {})["documents"]
        if listed and (listed[0].get("path") or "").endswith(design.name) and listed[0].get("editable"):
            return
        check(time.monotonic() < deadline, "the design did not open: " + repr(listed))
        time.sleep(0.2)


def main():
    if len(sys.argv) == 4 and sys.argv[1] == "--make-design":
        print(make_design(sys.argv[2], sys.argv[3]))
        return 0
    if len(sys.argv) != 3:
        print(__doc__, file=sys.stderr)
        return 2
    cli, design = sys.argv[1], Path(sys.argv[2]).resolve()
    env = dict(os.environ)
    LIVE.wait_for_listener(cli, env)
    bridge = None
    try:
        bridge = LIVE.Bridge(cli, env, design.parent / "bridge.stderr.log")
        response = bridge.request("initialize", {
            "protocolVersion": LIVE.PROTOCOL, "capabilities": {},
            "clientInfo": {"name": "mitcad-navigate", "version": "1"}})
        check(response["result"]["capabilities"]["resources"].get("subscribe") is True, "initialize: " + repr(response))
        bridge.send({"jsonrpc": "2.0", "method": "notifications/initialized"})
        wait_design(bridge, design)
        run_flow(bridge)
        bridge.finish()
        print("PASS: live MCP ui_navigate")
        return 0
    except Exception as error:  # noqa: BLE001 - the test reports any failure
        print("FAIL: live MCP ui_navigate: " + str(error), file=sys.stderr)
        return 1
    finally:
        if bridge is not None:
            bridge.stop()


if __name__ == "__main__":
    sys.exit(main())
