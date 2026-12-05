#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Scene-aware navigation over live MCP (mitcad#3224, GitHub mitcad/Mitcad#934)
against a running MitCad, through the actual bridge `mitcad-cli mcp --connect`.

Usage: ui-mcp-navigation.py --make-design <mitcad-cli> <folder>
       ui-mcp-navigation.py <mitcad-cli> <design.mitcad> <view x0> <view y0> <view x1> <view y1>

tools/ui-mcp-navigation-test.sh makes the design (a 20 mm cube at the
origin; a 10 mm cube in a component whose occurrence is turned a quarter
about z and moved 200 mm along x, so that it lies from (190, 0, 0) to
(200, 10, 10); a sketch on XY), opens it on Xvfb and gives the 3D view's
corners on the screen (xdotool moves the pointer there). The flow:
  - the catalog lists ui_pick and ui_bounds, the resources mitcad://camera;
  - ui_camera's viewport: the pointer at a known point of the view in its
    normalized coordinates, null once it is outside the view;
  - ui_pick on the cube from straight above: the centre, a known point, the
    pointer's point, a miss and the pointer outside the view; the turned and
    moved occurrence's cube with its occurrence and its box as placed; along
    x every hit near to far, and with selection: true only the selected
    cube, the cube in front of it neither hit nor hiding it; the selection
    unchanged by the picks;
  - ui_bounds of what is shown and of the selection;
  - ui_state in the sketch: its plane, the rotation locked (view_locked),
    freed by Lock Rotation; ui_pick, ui_bounds and the camera in the sketch
    and with a command panel open;
  - ui_camera's stream: 1000 moves sent within about a second reach the last
    pose, the replies say which pose each was and which one was drawn, no
    camera update comes after it (no backlog), the camera notifications are
    at most one per drawn frame, and end settles the view;
  - the camera resource: a single set names this connection, view.fit sends
    one notification, its cause command;
  - none of these calls changes the design or its undo history; isolating
    the cube leaves only its box in ui_bounds.
The coalescing itself (at most one pose per frame, the last one winning) is
the unit test latest_pose's, without a clock.
Only the standard library and xdotool are used.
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
QUARTER = math.pi / 2


def design_script():
    """mitcad-cli run's commands: the cube, the placed cube, a sketch on XY."""
    return [
        {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
                                       "length": 20, "width": 20, "height": 20, "operation": "new_body"}},
        {"cmd": "create_component", "name": "Placed",
         "transform": {"translation": [200, 0, 0], "rotation": {"axis": [0, 0, 1], "angle": QUARTER}}},
        {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"}, "corner": [0, 0],
                                       "length": 10, "width": 10, "height": 10, "operation": "new_body"}},
        {"cmd": "activate_component", "component": "C0"},
        {"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0, -40]}, {"id": "p2", "type": "point", "at": [20, -40]},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}},
        {"cmd": "set_origin_visible", "visible": False},
    ]


def make_design(cli, folder):
    folder = Path(folder)
    script = folder / "navigation.json"
    design = folder / "navigation.mitcad"
    script.write_text(json.dumps(design_script()), encoding="utf-8")
    made = subprocess.run([cli, "run", str(script), "--save", str(design)], capture_output=True, timeout=TIMEOUT)
    check(made.returncode == 0 and design.exists(),
          "mitcad-cli: " + made.stdout.decode("utf-8", "replace") + made.stderr.decode("utf-8", "replace"))
    return design


def near(a, b, tolerance):
    return abs(a - b) <= tolerance


def near3(a, b, tolerance):
    return a is not None and len(a) == 3 and all(near(x, y, tolerance) for x, y in zip(a, b))


def along(eye, target):
    """The unit direction from the eye to the target."""
    d = [t - e for e, t in zip(eye, target)]
    length = math.sqrt(sum(v * v for v in d))
    return [v / length for v in d]


def at_pose(camera, eye, target, height):
    """Whether the camera is at that pose: its target, direction and height
    (an orthographic camera's eye may slide along its line)."""
    return (near3(camera["target"], target, 1e-6) and near3(along(camera["eye"], camera["target"]),
                                                            along(eye, target), 1e-9)
            and near(camera["height"], height, 1e-6))


def depth(camera, point):
    """A point's distance from the camera's eye along its view direction."""
    return sum((p - e) * d for p, e, d in zip(point, camera["eye"], camera["direction"]))


class Pointer:
    """The pointer on Xvfb (xdotool), at points of the 3D view given in its
    normalized coordinates, or outside it."""

    def __init__(self, x0, y0, x1, y1):
        self.x0, self.y0, self.x1, self.y1 = x0, y0, x1, y1

    def at(self, x, y):
        sx = round(self.x0 + (x + 1) / 2 * (self.x1 - self.x0))
        sy = round(self.y0 + (1 - y) / 2 * (self.y1 - self.y0))
        self.move(sx, sy)

    def outside(self):
        width, height = (int(v) for v in subprocess.run(["xdotool", "getdisplaygeometry"], capture_output=True,
                                                         text=True, check=True).stdout.split())
        for sx, sy in ((self.x0 - 10, self.y0 + 10), (self.x1 + 10, self.y0 + 10),
                       (self.x0 + 10, self.y0 - 10), (self.x0 + 10, self.y1 + 10)):
            if 0 <= sx < width and 0 <= sy < height:
                self.move(sx, sy)
                return
        raise AssertionError("the 3D view covers the whole screen: no place outside it for the pointer")

    @staticmethod
    def move(sx, sy):
        subprocess.run(["xdotool", "mousemove", str(sx), str(sy)], check=True, timeout=TIMEOUT)
        time.sleep(0.3)


def camera_updates(bridge):
    return [note for note in bridge.notifications
            if note.get("method") == "notifications/resources/updated"
            and note.get("params", {}).get("uri") == CAMERA_URI]


def read_camera(bridge):
    text = bridge.request("resources/read", {"uri": CAMERA_URI})["result"]["contents"][0]["text"]
    return json.loads(text)


def wait_updates(bridge, count, what, seconds=10):
    """Until `count` camera notifications came (pings let them through)."""
    deadline = time.monotonic() + seconds
    while len(camera_updates(bridge)) < count:
        check(time.monotonic() < deadline, "no camera notification of " + what)
        time.sleep(0.05)
        bridge.request("ping")


def quiet(bridge, seconds=0.8):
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


def look(bridge, eye, target, up, height):
    camera = bridge.tool("ui_camera", {"eye": eye, "target": target, "up": up, "height": height,
                                       "projection": "orthographic"})
    check(camera["changed"] is True and camera["camera"]["projection"] == "orthographic", "ui_camera: " + repr(camera))
    return camera["camera"]


def check_picks(bridge, pointer, say):
    state = bridge.tool("ui_state", {})
    check(state["sketch"] is None and state["view_locked"] is None, "ui_state outside a sketch: " + repr(state))
    # The cube from straight above, 100 mm of the model top to bottom.
    camera = look(bridge, [10, 10, 1000], [10, 10, 20], [0, 1, 0], 100)
    width = camera["width"]
    picked = bridge.tool("ui_pick", {"at": ["center"]})
    now = bridge.tool("ui_camera", {})["camera"]
    hit = picked["picks"][0]
    check(hit is not None and near3(hit["point"], [10, 10, 20], 1e-6) and near3(hit["normal"], [0, 0, 1], 1e-9)
          and hit["uid"] == "F1.b0" and hit["occurrence"] == ""
          and near(hit["distance"], depth(now, [10, 10, 20]), 1e-6)
          and near3(hit["bbox"]["min"], [0, 0, 0], 1e-6) and near3(hit["bbox"]["max"], [20, 20, 20], 1e-6),
          "ui_pick at the centre: " + repr(picked))
    say("ok   ui_pick at the view's centre: (10, 10, 20) on the cube's top, its normal, body and box")
    # A known point: 5 mm right of the middle and 5 mm up (x = 10 + nx * width / 2).
    known = [10 / width, 0.1]
    picked = bridge.tool("ui_pick", {"at": [known, [-0.9, -0.9]]})
    check(picked["at"] == [known, [-0.9, -0.9]] and picked["picks"][1] is None
          and near3(picked["picks"][0]["point"], [15, 15, 20], 1e-6), "ui_pick at a known point: " + repr(picked))
    say("ok   ui_pick at a known point of the view: (15, 15, 20); a point beside the cube: null")
    # The pointer at that point: the viewport reports it, ui_pick takes it.
    pointer.at(*known)
    viewport = bridge.tool("ui_camera", {})["viewport"]
    cursor = viewport["cursor"]
    check(cursor is not None and near(cursor[0], known[0], 0.02) and near(cursor[1], known[1], 0.02)
          and isinstance(viewport["focused"], bool) and viewport["aspect"] > 0
          and near(viewport["aspect"], viewport["view_size"][0] / viewport["view_size"][1], 1e-9),
          "ui_camera's viewport with the pointer in the view: " + repr(viewport))
    picked = bridge.tool("ui_pick", {})
    hit = picked["picks"][0]
    check(picked["at"][0] is not None and hit is not None and hit["uid"] == "F1.b0"
          and near(hit["point"][0], 10 + picked["at"][0][0] * width / 2, 1e-3)
          and near(hit["point"][1], 10 + picked["at"][0][1] * camera["height"] / 2, 1e-3)
          and near(hit["point"][2], 20, 1e-6), "ui_pick at the pointer: " + repr(picked))
    say("ok   the pointer at [%.3f, %.3f] in the view's normalized coordinates; ui_pick there hits (%.2f, %.2f, 20)"
        % (cursor[0], cursor[1], hit["point"][0], hit["point"][1]))
    pointer.outside()
    viewport = bridge.tool("ui_camera", {})["viewport"]
    check(viewport["cursor"] is None, "ui_camera's viewport with the pointer outside the view: " + repr(viewport))
    picked = bridge.tool("ui_pick", {"at": ["cursor", "center"]})
    check(picked["at"][0] is None and picked["picks"][0] is None and picked["picks"][1] is not None,
          "ui_pick with the pointer outside the view: " + repr(picked))
    say("ok   the pointer outside the view: cursor null, its pick null, the centre's still there")

    # The turned and moved occurrence, from straight above.
    look(bridge, [195, 5, 1000], [195, 5, 10], [0, 1, 0], 50)
    hit = bridge.tool("ui_pick", {"at": ["center"]})["picks"][0]
    check(hit is not None and near3(hit["point"], [195, 5, 10], 1e-6) and near3(hit["normal"], [0, 0, 1], 1e-9)
          and hit["uid"] != "F1.b0" and hit["occurrence"] != ""
          and near3(hit["bbox"]["min"], [190, 0, 0], 1e-6) and near3(hit["bbox"]["max"], [200, 10, 10], 1e-6),
          "ui_pick on the placed occurrence: " + repr(hit))
    placed = {"kind": "body", "owner": hit["uid"], "occurrence": hit["occurrence"]}
    say("ok   ui_pick on the turned and moved occurrence %s: its body %s and its box as placed"
        % (hit["occurrence"], hit["uid"]))

    # Along x: the cube hides the placed one.
    look(bridge, [-1000, 5, 5], [100, 5, 5], [0, 0, 1], 50)
    hits = bridge.tool("ui_pick", {"at": ["center"], "first": False})["picks"][0]
    check(hits is not None and [round(h["point"][0], 6) for h in hits] == [0, 20, 190, 200]
          and [h["uid"] for h in hits] == ["F1.b0", "F1.b0", placed["owner"], placed["owner"]]
          and near3(hits[0]["normal"], [-1, 0, 0], 1e-9) and near3(hits[1]["normal"], [1, 0, 0], 1e-9),
          "ui_pick's hits near to far: " + repr(hits))
    nearest = bridge.tool("ui_pick", {"at": ["center"]})["picks"][0]
    check(nearest["uid"] == "F1.b0" and near(nearest["point"][0], 0, 1e-6), "the nearest hit: " + repr(nearest))
    bridge.tool("ui_select", {"items": [placed], "reveal": "none"})
    selected = bridge.tool("ui_state", {})["selection"]
    only = bridge.tool("ui_pick", {"at": ["center"], "selection": True})["picks"][0]
    check(only is not None and only["uid"] == placed["owner"] and near(only["point"][0], 190, 1e-6)
          and near3(only["normal"], [-1, 0, 0], 1e-9), "ui_pick of the selection only: " + repr(only))
    check(bridge.tool("ui_state", {})["selection"] == selected, "the picks changed the selection")
    bounds = bridge.tool("ui_bounds", {"of": "selection"})
    check(bounds["count"] == 1 and near3(bounds["bounds"]["min"], [190, 0, 0], 1e-6)
          and near3(bounds["bounds"]["max"], [200, 10, 10], 1e-6), "ui_bounds of the selection: " + repr(bounds))
    bridge.tool("ui_select", {"items": [], "reveal": "none"})
    empty = bridge.tool("ui_pick", {"at": ["center"], "selection": True})["picks"][0]
    check(empty is None, "ui_pick of an empty selection: " + repr(empty))
    check(bridge.tool("ui_bounds", {"of": "selection"})["bounds"] is None, "ui_bounds of an empty selection")
    say("ok   along x: hits at x 0, 20, 190, 200 near to far; with selection: true only the selected cube at x 190,"
        " the cube in front neither hit nor hiding; the selection unchanged; its bounds")
    shown = bridge.tool("ui_bounds", {})
    check(shown["of"] == "shown" and shown["count"] == 2 and near3(shown["bounds"]["min"], [0, 0, 0], 1e-6)
          and near3(shown["bounds"]["max"], [200, 20, 20], 1e-6)
          and near3(shown["bounds"]["center"], [100, 10, 10], 1e-6), "ui_bounds of what is shown: " + repr(shown))
    say("ok   ui_bounds of what is shown: (0, 0, 0) to (200, 20, 20), both bodies, the occurrence placed")


def check_sketch_and_command(bridge, say):
    edited = bridge.tool("ui_command", {"edit": "F3"})
    check(edited.get("mode") == "sketch", "the sketch did not open: " + repr(edited))
    state = bridge.tool("ui_state", {})
    plane = state["sketch"]["plane"]
    check(near3(plane["origin"], [0, 0, 0], 1e-9) and near3(plane["normal"], [0, 0, 1], 1e-9)
          and near3(plane["x_axis"], [1, 0, 0], 1e-9) and state["sketch"]["rotation_locked"] is True
          and state["view_locked"] == "rotation", "ui_state in the sketch: " + repr(state))
    picked = bridge.tool("ui_pick", {"at": ["center", [0.5, 0.5]], "first": False})
    check(len(picked["picks"]) == 2, "ui_pick in the sketch: " + repr(picked))
    check(bridge.tool("ui_bounds", {})["bounds"] is not None, "ui_bounds in the sketch")
    check(bridge.tool("ui_camera", {})["camera"]["height"] > 0, "ui_camera in the sketch")
    bridge.tool("ui_command", {"id": "view.space_mouse_lock_rotation"})
    state = bridge.tool("ui_state", {})
    check(state["mode"] == "sketch" and state["sketch"]["rotation_locked"] is False and state["view_locked"] is None,
          "Lock Rotation freed in the sketch: " + repr(state))
    bridge.tool("ui_command", {"finish": "cancel"})
    check(bridge.tool("ui_state", {})["mode"] != "sketch", "the sketch was not left")
    say("ok   in the sketch: its plane (origin, normal, x axis), the rotation locked and then freed by Lock Rotation;"
        " ui_pick, ui_bounds and ui_camera answer")
    opened = bridge.tool("ui_command", {"id": "solid.extrude", "finish": "keep_open"})
    check(opened.get("open") is True, "Extrude's panel did not stay open: " + repr(opened))
    check(bridge.tool("ui_state", {})["mode"] == "command", "not in a command")
    check(len(bridge.tool("ui_pick", {"at": ["center"]})["picks"]) == 1, "ui_pick in a command")
    check(bridge.tool("ui_bounds", {})["count"] == 2, "ui_bounds in a command")
    moved = bridge.tool("ui_camera", {"motion": "move", "height": 120})
    check(moved["motion"] == "move" and moved["pose"] == 1, "a move in a command: " + repr(moved))
    ended = bridge.tool("ui_camera", {"motion": "end"})
    check(ended["streamed"] is True and near(ended["camera"]["height"], 120, 1e-6), "the end in a command: " + repr(ended))
    check(bridge.tool("ui_state", {})["mode"] == "command", "the camera calls ended the command")
    bridge.tool("ui_command", {"finish": "cancel"})
    say("ok   with Extrude's panel open: ui_pick, ui_bounds and a stream of poses answer, the panel stays open")


def check_stream(bridge, say):
    target = [10, 10, 10]
    radius = 300.0
    look(bridge, [10, -290, 10], target, [0, 0, 1], 80)
    bridge.request("resources/subscribe", {"uri": CAMERA_URI})
    quiet(bridge, 0.5)
    bridge.notifications.clear()

    def eye(i):
        angle = 2 * math.pi * i / 4000  # a quarter turn over the stream
        return [target[0] + radius * math.sin(angle), target[1] - radius * math.cos(angle), target[2] + 100]

    count = 1000
    first_id = bridge.next_id + 1
    replies = {}
    # Ten batches of a hundred moves, a tenth of a second apart: about one
    # second, faster than the view draws.
    for batch in range(10):
        for i in range(batch * 100 + 1, batch * 100 + 101):
            bridge.send({"jsonrpc": "2.0", "id": first_id + i - 1, "method": "tools/call",
                         "params": {"name": "ui_camera",
                                    "arguments": {"motion": "move", "eye": eye(i), "target": target, "up": [0, 0, 1],
                                                  "height": 80}}})
        time.sleep(0.1)
    while len(replies) < count:
        message = bridge.receive()
        if message is None:
            continue
        if "id" not in message and "method" in message:
            bridge.notifications.append(message)
            continue
        check("error" not in message and not message["result"].get("isError", False),
              "a move was refused: " + repr(message)[:2000])
        replies[message["id"] - first_id + 1] = message["result"]["structuredContent"]
    bridge.next_id = first_id + count - 1
    poses = [replies[i]["pose"] for i in range(1, count + 1)]
    applied = [replies[i]["applied_pose"] for i in range(1, count + 1)]
    check(poses == list(range(1, count + 1)), "the moves' pose numbers: " + repr(poses[:20]))
    check(all(a <= p for a, p in zip(applied, poses)) and applied == sorted(applied),
          "applied_pose runs ahead or back: " + repr(applied[:50]))
    check(all(set(replies[i]["camera"]) == {"eye", "target", "up", "height", "projection"}
              for i in (1, count)), "a move's reply is not compact: " + repr(replies[1]))
    # The last pose is reached without a backlog: drawn at the next frame,
    # and nothing moves the camera after it.
    last = eye(count)
    deadline = time.monotonic() + 10
    while True:
        camera = bridge.tool("ui_camera", {})["camera"]
        if at_pose(camera, last, target, 80):
            break
        check(time.monotonic() < deadline, "the stream did not reach its last pose: " + repr(camera))
        time.sleep(0.05)
    reached = len(camera_updates(bridge))
    revision = bridge.tool("ui_camera", {})["revision"]
    quiet(bridge, 1.0)
    check(len(camera_updates(bridge)) <= reached + 1 and bridge.tool("ui_camera", {})["revision"] <= revision + 1,
          "camera updates went on after the last pose: %d then %d" % (reached, len(camera_updates(bridge))))
    ended = bridge.tool("ui_camera", {"motion": "end"})
    check(ended["streamed"] is True and ended["submitted"] == count and ended["applied_pose"] == count
          and ended["drawn"] + ended["coalesced"] == count and ended["drawn"] <= ended["frames"] + 1
          and at_pose(ended["camera"], last, target, 80), "the stream's end: " + repr(ended))
    updates = len(camera_updates(bridge))
    check(0 < updates <= ended["frames"] + 2, "%d camera notifications for %d frames" % (updates, ended["frames"]))
    say("ok   1000 moves in about a second: the last pose reached, %d drawn in %d frames, %d replaced before a frame,"
        " %d camera notifications, none after the last pose" % (ended["drawn"], ended["frames"], ended["coalesced"],
                                                                updates))
    # The stream's end reaches the resource with the next drawn frame, also
    # when its last pose was drawn already and the camera keeps still.
    deadline = time.monotonic() + 10
    resource = read_camera(bridge)
    while resource["motion"] is not False and time.monotonic() < deadline:
        time.sleep(0.05)
        bridge.request("ping")
        resource = read_camera(bridge)
    check(resource["cause"] == "mcp" and resource["own"] is True and resource["motion"] is False
          and at_pose(resource["camera"], last, target, 80),
          "the camera resource after the stream: " + repr(resource))


def check_fit_notification(bridge, say):
    quiet(bridge, 0.5)
    bridge.notifications.clear()
    look(bridge, [500, -500, 500], [300, 0, 0], [0, 0, 1], 900)
    wait_updates(bridge, 1, "a single ui_camera set")
    quiet(bridge, 0.5)
    resource = read_camera(bridge)
    check(resource["cause"] == "mcp" and resource["own"] is True and resource["client"] == "mitcad-navigation",
          "the camera resource after a single set: " + repr(resource))
    bridge.notifications.clear()
    fitted = bridge.tool("ui_command", {"id": "view.fit"})
    check("camera" in fitted, "view.fit: " + repr(fitted))
    wait_updates(bridge, 1, "view.fit")
    quiet(bridge, 1.0)
    updates = camera_updates(bridge)
    resource = read_camera(bridge)
    check(len(updates) == 1 and resource["cause"] == "command" and resource["own"] is False,
          "view.fit: %d camera notifications, resource %r" % (len(updates), resource))
    say("ok   the camera resource: a single set named as this connection's; view.fit one notification, cause command")
    bridge.request("resources/unsubscribe", {"uri": CAMERA_URI})


def run_flow(bridge, pointer, say=print):
    tools = {tool["name"] for tool in bridge.request("tools/list")["result"]["tools"]}
    check({"ui_pick", "ui_bounds", "ui_camera", "ui_state"} <= tools, "the live catalog: " + repr(sorted(tools)))
    uris = [row["uri"] for row in bridge.request("resources/list")["result"]["resources"]]
    check(CAMERA_URI in uris, "the resources: " + repr(uris))
    before, modified = history(bridge)
    check_picks(bridge, pointer, say)
    check_sketch_and_command(bridge, say)
    # The camera alone: not even an unsaved change.
    camera_only, modified_before = history(bridge)
    check_stream(bridge, say)
    check_fit_notification(bridge, say)
    after, modified_after = history(bridge)
    check(after == before and camera_only == before and modified_after == modified_before,
          "the calls changed the design or its history: %r, then %r (unsaved changes %r, then %r)"
          % (before, after, modified_before, modified_after))
    say("ok   the design and its undo history as they were (undo depth %d, unsaved changes %r)" % (before[0], modified))
    # Isolation: only the isolated cube is shown and bounded.
    bridge.tool("model_command", {"command": {"cmd": "set_isolation", "items": [{"body": "F1.b0"}]}})
    isolated = bridge.tool("ui_bounds", {})
    check(isolated["count"] == 1 and near3(isolated["bounds"]["max"], [20, 20, 20], 1e-6),
          "ui_bounds with the cube isolated: " + repr(isolated))
    bridge.tool("model_command", {"command": {"cmd": "set_isolation", "items": []}})
    check(bridge.tool("ui_bounds", {})["count"] == 2, "ui_bounds after the isolation")
    say("ok   ui_bounds with the cube isolated: only its box")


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
    if len(sys.argv) != 7:
        print(__doc__, file=sys.stderr)
        return 2
    cli, design = sys.argv[1], Path(sys.argv[2]).resolve()
    pointer = Pointer(*(int(value) for value in sys.argv[3:7]))
    env = dict(os.environ)
    LIVE.wait_for_listener(cli, env)
    bridge = None
    try:
        bridge = LIVE.Bridge(cli, env, design.parent / "bridge.stderr.log")
        response = bridge.request("initialize", {
            "protocolVersion": LIVE.PROTOCOL, "capabilities": {},
            "clientInfo": {"name": "mitcad-navigation", "version": "1"}})
        check(response["result"]["capabilities"]["resources"].get("subscribe") is True, "initialize: " + repr(response))
        bridge.send({"jsonrpc": "2.0", "method": "notifications/initialized"})
        wait_design(bridge, design)
        run_flow(bridge, pointer)
        bridge.finish()
        print("PASS: live MCP scene-aware navigation")
        return 0
    except Exception as error:  # noqa: BLE001 - the test reports any failure
        print("FAIL: live MCP scene-aware navigation: " + str(error), file=sys.stderr)
        return 1
    finally:
        if bridge is not None:
            bridge.stop()


if __name__ == "__main__":
    sys.exit(main())
