# SPDX-License-Identifier: MIT
"""Update Link keeps drawing dimensions and joints on the faces of a linked
part whose Sketch1 moved them (mitcad#3643, GitHub mitcad/Mitcad#1242), on
a board made as the report describes it (no file of the report is used).

The board (`v1/brace.mitcad`, made by one command array through
`mitcad-cli mcp`, whose entries refer to each other's results): a 15 x 5.5
in rectangle with two 0.5 in holes in Sketch1, extruded 0.75 in. Its corner
and the holes' centres are point coordinates written as parameters
(length, width, hole_a, hole_b, hole_y; mitcad#1897), so the edit of the
report is a change of those values: `v2/brace.mitcad` is the same design
with the board 6 in wide and the holes moved, no feature added or removed.
A third design, `v3/brace.mitcad`, is made the same way without the second
hole: a face that is gone.

An assembly (`mitcad-cli run`) links the board of `v1/`, grounds it, and
joins two small cylinders rigidly with their bottoms onto it: Pin onto the
first hole's round face, Block onto the side the width moves. Its drawing's
top view of the board has the five dimensions of the report: the overall
length, the first hole from one end, the second hole from the other end,
the first hole from the side that stays, and the first hole's diameter. The
faces come from the assembly read with `mitcad-cli mcp` (read only).

Update Link with `v2/` as the folder (`update_link` with `base`), the
design's opening (`update_links` with `base`), and the same design saved
as before its link recorded its faces' names (the record taken out of the
file: opened with its unchanged `v1/` first, which records them, then
Update Link): each time the five dimensions are not broken and name no
face that is gone; the hole positions change by the moves (12.7 mm each
from its end, 6.35 mm from the side), the length and the diameter stay;
both joints hold, Pin's frame on the first hole's new axis and Block's on
the side's new plane, and each names the face the new board has there.

With `v3/`: Update Link's preview (the `link_update_preview` query, asked
with `mitcad-cli run --query`) lists the second hole's dimension and
nothing else; Update Link asked to hold when it would leave items broken
(`hold_if_breaking`, `mitcad-cli run`: MCP does not run commands that read
files) changes nothing (the saved design is the one opened, the
dimensions show what they did); made, that dimension is broken and names a
face that is gone (it is not taken for the first hole), the others are
not.

  python3 link-face-names-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import queue
import re
import shutil
import subprocess
import sys
import threading

import test_time_scale

TIMEOUT = test_time_scale.limit(600)
PROTOCOL = "2025-11-25"
INCH = 25.4
PLACE = 1e-3  # mm: a frame, a dimension's value
V1 = {"length": 15 * INCH, "width": 5.5 * INCH, "hole_a": 2 * INCH, "hole_b": 13 * INCH,
      "hole_y": 2.75 * INCH}
V2 = {"length": 15 * INCH, "width": 6 * INCH, "hole_a": 2.5 * INCH, "hole_b": 12.5 * INCH,
      "hole_y": 3 * INCH}
THICK = 0.75 * INCH
HOLE = 0.5 * INCH


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


class Cli:
    def __init__(self, cli, work):
        self.cli = cli
        self.work = work

    def call(self, args, what):
        result = subprocess.run([self.cli] + args, capture_output=True, text=True,
                                timeout=TIMEOUT, check=False)
        check(result.returncode == 0,
              f"{what} ({result.returncode}):\n{result.stdout}{result.stderr}")
        return result.stdout

    def run(self, name, steps, opened=None, save=None, query=None):
        """Runs the steps; with `query`, asks it after them and answers it
        (`--query`)."""
        script = os.path.join(self.work, f"{name}.json")
        with open(script, "w", encoding="utf-8") as f:
            json.dump(steps, f, indent=1)
        args = ["run", script]
        if opened:
            args += ["--open", opened]
        if save:
            args += ["--save", save]
        asked = os.path.join(self.work, f"{name}-query.json")
        answered = os.path.join(self.work, f"{name}-answer.json")
        if query:
            with open(asked, "w", encoding="utf-8") as f:
                json.dump(query, f)
            args += ["--query", asked, answered]
        out = self.call(args, name)
        if not query:
            return out
        with open(answered, encoding="utf-8") as f:
            return json.load(f)


class Session:
    """mitcad-cli mcp over stdin and stdout, a reader thread for timeouts."""

    def __init__(self, cli, workspace, read_only=True):
        log = "mcp-stderr.txt" if read_only else "mcp-writable-stderr.txt"
        self.stderr = open(os.path.join(workspace, log), "wb")
        command = [cli, "mcp", "--workspace", workspace] + (["--read-only"] if read_only else [])
        self.process = subprocess.Popen(command, stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=self.stderr)
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self.read, daemon=True).start()
        self.request("initialize", {"protocolVersion": PROTOCOL, "capabilities": {},
                                    "clientInfo": {"name": "mitcad-link-face-names-test",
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
            sys.exit(f"FAIL: {method} timed out")
        if not line:
            sys.exit(f"FAIL: mitcad-cli mcp ended at {method}")
        response = json.loads(line)
        if response.get("id") != self.next_id or "error" in response:
            sys.exit(f"FAIL: {method}: {response}")
        return response["result"]

    def notify(self, method):
        message = {"jsonrpc": "2.0", "method": method}
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()

    def tool(self, name, arguments):
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        content = result.get("structuredContent", {})
        if result.get("isError"):
            sys.exit(f"FAIL: {name} {json.dumps(arguments)}: {content}")
        return content

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


class Opened:
    """A design opened read-only through MCP (its links not refreshed)."""

    def __init__(self, session, path):
        self.session = session
        self.path = path
        self.document = session.tool("document_open", {"path": path})["document"]

    def query(self, request):
        return self.session.tool("model_query",
                                 {"document": self.document, "query": request})["result"]

    def close(self):
        self.session.tool("document_close", {"document": self.document})


def near(a, b, tolerance=PLACE):
    return len(a) == len(b) and all(abs(x - y) <= tolerance for x, y in zip(a, b))


def brace(values, second_hole=True):
    """The board's steps: its parameters, Sketch1 and the extrude."""
    steps = [{"cmd": "add_parameter", "name": name, "value": value}
             for name, value in values.items()]
    sketch = {"ref": "sk.uid"}
    steps += [
        {"cmd": "sketch.create", "as": "sk"},
        {"cmd": "sketch.rectangle", "sketch": sketch, "mode": "two_point",
         "a": ["0", "0"], "b": ["length", "width"]},
    ]
    holes = ["hole_a", "hole_b"] if second_hole else ["hole_a"]
    for i, x in enumerate(holes):
        steps += [
            {"cmd": "sketch.circle", "sketch": sketch, "mode": "center", "as": f"h{i}",
             "center": [x, "hole_y"], "radius": HOLE / 2},
            {"cmd": "sketch.add_dimension", "sketch": sketch, "value": HOLE / 2,
             "dimension": {"type": "radius", "curve": {"ref": f"h{i}.made.0"}}},
        ]
    steps += [
        {"cmd": "add_feature", "def": {
            "type": "extrude", "profiles": [{"sketch": sketch, "point": [values["length"] / 2, 5]}],
            "extent": {"type": "distance", "distance": THICK}, "operation": "new_body"}},
    ]
    return steps


def edited(values):
    """Sketch1 edited: its parameters set to `values`."""
    return [{"cmd": "set_parameter", "name": name, "value": value}
            for name, value in values.items()]


def make_board(session, steps, save, opened=None):
    """A board made by one command array through MCP (its entries refer to
    each other's results, `as` and `ref`, which only arrays take), on a new
    design or on `opened`, saved to `save` (paths in the work folder); it
    has one body."""
    if opened:
        document = session.tool("document_open", {"path": opened})["document"]
    else:
        document = session.tool("document_create", {})["document"]
    answer = session.tool("model_command", {"document": document, "command": steps})
    result = answer.get("result", answer)
    check(not (isinstance(result, dict) and result.get("stopped_at") is not None),
          f"{save}: the board's steps stopped: {result}")
    bodies = session.tool("model_query", {"document": document,
                                          "query": {"query": "bodies"}})["result"]
    check(isinstance(bodies, list) and len(bodies) == 1, f"{save}: the board has bodies {bodies}")
    session.tool("document_save", {"document": document, "path": save})
    session.tool("document_close", {"document": document, "discard": True})


def setup(board, base):
    """The assembly: the board linked and grounded, Pin and Block."""
    steps = [
        {"cmd": "insert_component", "path": board, "base": base, "name": "Brace"},
        {"cmd": "ground_occurrence", "occurrence": "Brace:1"},
    ]
    for name, z, diameter in (("Pin", 100, 10), ("Block", 200, 20)):
        steps += [
            {"cmd": "activate_component", "component": "Root"},
            {"cmd": "create_component", "name": name, "transform": {"translation": [0, 0, z]}},
            {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
                                           "diameter": diameter, "height": 8,
                                           "operation": "new_body"}},
        ]
    steps.append({"cmd": "activate_component", "component": "Root"})
    return steps


def saved(path):
    with open(path, encoding="utf-8") as f:
        return json.load(f)


def linked(holder):
    """The board's base feature and the cylinders' features, by the saved
    design."""
    design = saved(holder)
    components = design.get("components", [])
    feature = next((c["link"]["feature"] for c in components
                    if c.get("name") == "Brace" and isinstance(c.get("link"), dict)), None)
    check(feature is not None, f"{holder}: no linked component Brace in {components}")
    names = {c["uid"]: c.get("name") for c in components}
    cylinders = {names.get(f.get("component")): f["uid"] for f in design.get("features", [])
                 if f.get("type") == "cylinder"}
    check("Pin" in cylinders and "Block" in cylinders, f"{holder}: the cylinders are {cylinders}")
    return feature, cylinders


def board_faces(opened, body, feature):
    """The board's faces by their parts: the ends, sides, top and bottom by
    their planes, the holes by their axes' x."""
    prefix = f"{feature}:import("
    faces = {}
    holes = []
    for face in opened.query({"query": "faces", "body": body, "geometry": True, "most": 100000}):
        name = next((n for n in face["names"] if n.startswith(prefix)), None)
        if name is None:
            continue
        if face.get("surface") == "plane":
            normal, origin = face["normal"], face["origin"]
            axis = max(range(3), key=lambda k: abs(normal[k]))
            faces[("x", "y", "z")[axis] + f"{origin[axis]:.3f}"] = name
        elif face.get("surface") == "cylinder":
            holes.append((face["origin"][0], face["origin"][1], name))
    holes.sort()
    return faces, holes


def plane_face(faces, axis, at):
    key = f"{axis}{at:.3f}"
    check(key in faces, f"no face on the plane {axis} = {at:.3f}: {sorted(faces)}")
    return faces[key]


def hole_face(holes, x):
    found = [name for hx, _, name in holes if abs(hx - x) <= PLACE]
    check(found, f"no hole with its axis at x = {x:.3f}: {holes}")
    return found[0]


def edge(a, b):
    return "E{" + "|".join(sorted([a, b])) + "}"


def annotations(steps, values, faces, holes, body, path):
    """The drawing's top view of the board and its five dimensions."""
    top = plane_face(faces, "z", THICK)
    end0 = plane_face(faces, "x", 0.0)
    end1 = plane_face(faces, "x", values["length"])
    side0 = plane_face(faces, "y", 0.0)
    hole_a = hole_face(holes, values["hole_a"])
    hole_b = hole_face(holes, values["hole_b"])

    def pick(face):
        return {"body": body, "occurrence": path, "edge": edge(top, face)}

    steps += [
        {"cmd": "add_drawing", "size": "A3"},
        {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
         "at": [200, 150], "scale": "1:4"},
    ]
    dimensions = [
        ("length", "linear", [pick(end0), pick(end1)], "horizontal", [200, 200]),
        ("hole A from its end", "linear", [pick(end0), pick(hole_a)], "horizontal", [150, 190]),
        ("hole B from its end", "linear", [pick(end1), pick(hole_b)], "horizontal", [260, 190]),
        ("hole A from the side", "linear", [pick(side0), pick(hole_a)], "vertical", [120, 150]),
        ("hole A's diameter", "diameter", [pick(hole_a)], None, None),
    ]
    for _, kind, picks, along, at in dimensions:
        command = {"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": kind,
                   "picks": picks}
        if along:
            command["along"] = along
        if at:
            command["at"] = at
        steps.append(command)
    return [what for what, *_ in dimensions]


def values_of(opened):
    """Per annotation of the drawing: broken, its value as a number."""
    sheet = opened.query({"query": "drawing", "drawing": "D1"})["sheets"][0]
    found = {}
    for a in sheet.get("annotations", []):
        label = a.get("label") or ""
        number = re.search(r"-?\d+(\.\d+)?", label.replace(",", "."))
        found[a["id"]] = (bool(a.get("broken")), float(number.group(0)) if number else None, a)
    return found


def drawing_picks(path):
    """Per annotation of the saved drawing, its picks' references."""
    design = saved(path)
    found = {}
    for drawing in design.get("drawings", []):
        for sheet in drawing.get("sheets", []):
            for view in sheet.get("views", []):
                for a in view.get("annotations", []):
                    found[a["id"]] = json.dumps(a.get("picks", []))
    return found


def joints_of(opened):
    return {j["name"]: j for j in opened.query({"query": "joints"})["joints"]}


def origin_b(joint):
    return ((joint.get("frames") or {}).get("b") or {}).get("origin") or []


def joint_faces(path):
    return {f["name"]: f["b"]["geometry"].get("face") for f in saved(path).get("features", [])
            if f.get("type") == "joint"}


def comparable(design):
    """What an update that changed nothing leaves as it was."""
    return {key: design.get(key) for key in ("features", "components", "occurrences",
                                             "drawings", "parameters")}


def check_updated(session, relative, path, reference, how):
    """The design at `path` (`relative` in the work folder) after the board
    of `v2/` was taken: the five dimensions not broken, on faces the board
    has, with the values the edit gives them; the joints holding on the
    faces at their new places."""
    before, joints_before, dimensions, body, feature = reference
    opened = Opened(session, relative)
    after, joints_after = values_of(opened), joints_of(opened)
    faces_after, holes_after = board_faces(opened, body, feature)
    opened.close()
    moved = [0.0, V2["hole_a"] - V1["hole_a"], V1["hole_b"] - V2["hole_b"],
             V2["hole_y"] - V1["hole_y"], 0.0]
    picks_after = drawing_picks(path)
    for (id_, (was_broken, was, _)), what, change in zip(sorted(before.items()), dimensions, moved):
        broken, now, shown = after.get(id_, (True, None, None))
        check(not was_broken and was is not None, f"{what} ({id_}) before the update: {before[id_]}")
        check(not broken and now is not None,
              f"{how}: {what} ({id_}) is broken after the Sketch1 edit: {shown}; picks "
              f"{picks_after.get(id_)}")
        check(":replaced(" not in picks_after.get(id_, ""),
              f"{how}: {what} ({id_}) names a face that is gone: {picks_after.get(id_)}")
        check(abs((now - was) - change) <= PLACE,
              f"{how}: {what} ({id_}) went from {was} to {now}, not by {change:.3f}")
        print(f"ok   {how}: {what}: {was:.3f} -> {now:.3f}")
    names_after = joint_faces(path)
    new_hole = hole_face(holes_after, V2["hole_a"])
    new_side = plane_face(faces_after, "y", V2["width"])
    for joint, face in (("OnPin", new_hole), ("OnBlock", new_side)):
        new = joints_after.get(joint) or {}
        check(new.get("state") == "placed" and new.get("solved"),
              f"{how}: {joint} does not hold after the Sketch1 edit: {new}")
        check(names_after.get(joint) == face,
              f"{how}: {joint} names {names_after.get(joint)}, not the face {face} at its new place")
    pin = origin_b(joints_after["OnPin"])
    check(near(pin[:2], [V2["hole_a"], V2["hole_y"]]),
          f"{how}: OnPin's frame is at {pin}, not on the first hole's new axis "
          f"({V2['hole_a']:.3f}, {V2['hole_y']:.3f}); before {origin_b(joints_before['OnPin'])}")
    block = origin_b(joints_after["OnBlock"])
    check(len(block) == 3 and abs(block[1] - V2["width"]) <= PLACE,
          f"{how}: OnBlock's frame is at {block}, not on the side's new plane "
          f"y = {V2['width']:.3f}")
    print(f"ok   {how}: both joints hold, their frames on the hole's and the side's new places")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    cli = Cli(args.cli, work)
    project = os.path.join(work, "project")
    cli.call(["project", "init", project, "--no-history"], "project init")
    folders = {v: os.path.join(project, v) for v in ("v1", "v2", "v3")}
    for folder in folders.values():
        os.makedirs(folder)
    board = os.path.join(folders["v1"], "brace.mitcad")
    writable = Session(args.cli, work, read_only=False)
    make_board(writable, brace(V1), "project/v1/brace.mitcad")
    # The edit of the report: Sketch1's sizes, nothing added or removed.
    make_board(writable, edited(V2), "project/v2/brace.mitcad", opened="project/v1/brace.mitcad")
    make_board(writable, brace(V1, second_hole=False), "project/v3/brace.mitcad")
    writable.close()
    check(all(os.path.isfile(os.path.join(folders[v], "brace.mitcad")) for v in folders),
          f"the boards are not all saved in {project}")

    holder = os.path.join(folders["v1"], "holder.mitcad")
    cli.run("holder", setup(board, folders["v1"]), save=holder)
    feature, cylinders = linked(holder)
    body = f"{feature}.b0"
    session = Session(args.cli, work)
    opened = Opened(session, "project/v1/holder.mitcad")
    faces, holes = board_faces(opened, body, feature)
    path = next((i["path"] if isinstance(i["path"], str) else "/".join(map(str, i["path"]))
                 for i in opened.query({"query": "instances"}) if i.get("body") == body), None)
    opened.close()
    check(len(holes) >= 2 and path, f"the linked board's faces {faces}, holes {holes}, path {path}")
    print(f"ok   the linked board: {len(faces)} planar faces, holes {holes}, placed as {path}")

    hole_a = hole_face(holes, V1["hole_a"])
    side1 = plane_face(faces, "y", V1["width"])
    steps = []
    for name, face in (("Pin", hole_a), ("Block", side1)):
        steps.append({"cmd": "add_joint", "kind": "rigid", "flip": True, "name": f"On{name}",
                      "a": {"occurrence": f"{name}:1",
                            "geometry": {"body": f"{cylinders[name]}.b0",
                                         "face": f"{cylinders[name]}:bottom"}},
                      "b": {"occurrence": "Brace:1", "geometry": {"body": body, "face": face}}})
    steps.append({"expect": {"query": {"query": "joints"}, "result": {"joints": [
        {"name": "OnPin", "state": "placed", "solved": True},
        {"name": "OnBlock", "state": "placed", "solved": True}]}}})
    dimensions = annotations(steps, V1, faces, holes, body, path)
    joined = os.path.join(folders["v1"], "joined.mitcad")
    cli.run("joined", steps, opened=holder, save=joined)
    opened = Opened(session, "project/v1/joined.mitcad")
    before, joints_before = values_of(opened), joints_of(opened)
    opened.close()
    check(len(before) == 5, f"the drawing has {len(before)} annotations: {before}")
    reference = (before, joints_before, dimensions, body, feature)

    # Update Link (explicit), the design's opening (automatic), and a link
    # saved before its bodies recorded their faces' names: opened with its
    # unchanged file first, which gives them, then updated.
    explicit = os.path.join(folders["v2"], "updated.mitcad")
    cli.run("update", [{"cmd": "update_link", "component": "Brace", "base": folders["v2"]}],
            opened=joined, save=explicit)
    check_updated(session, "project/v2/updated.mitcad", explicit, reference, "Update Link")
    automatic = os.path.join(folders["v2"], "opened.mitcad")
    cli.run("opened", [{"cmd": "update_links", "base": folders["v2"]}], opened=joined,
            save=automatic)
    check_updated(session, "project/v2/opened.mitcad", automatic, reference, "update_links")
    design = saved(joined)
    stripped = 0
    for f in design.get("features", []):
        if f.get("type") == "base":
            for b in f.get("bodies", []):
                stripped += b.pop("source", None) is not None
    check(stripped >= 1, f"{joined}: no linked body records its faces' names")
    legacy = os.path.join(folders["v1"], "legacy.mitcad")
    with open(legacy, "w", encoding="utf-8") as f:
        json.dump(design, f, indent=1)
    older = os.path.join(folders["v2"], "older.mitcad")
    cli.run("older", [{"cmd": "update_links", "base": folders["v1"]},
                      {"cmd": "update_link", "component": "Brace", "base": folders["v2"]}],
            opened=legacy, save=older)
    check_updated(session, "project/v2/older.mitcad", older, reference, "a link saved before")

    # A face that is gone: the preview first (`link_update_preview`, the
    # update's own reads and following, nothing changed), then Update Link
    # asked to hold, then made. update_link reads files, which MCP does not
    # run: both through mitcad-cli run.
    preview = cli.run("preview", [{"comment": "Update Link's preview with the second hole gone"}],
                      opened=joined,
                      query={"query": "link_update_preview", "component": "Brace",
                             "base": folders["v3"]})
    broken = preview.get("broken") or []
    check(len(broken) == 1 and broken[0].get("kind") == "drawing_annotation"
          and broken[0].get("annotation") == 3 and broken[0].get("type") == "linear",
          f"the preview does not list the second hole's dimension alone: {preview}")
    held = os.path.join(folders["v3"], "held.mitcad")
    cli.run("held", [{"cmd": "update_link", "component": "Brace", "base": folders["v3"],
                      "hold_if_breaking": True}], opened=joined, save=held)
    # Nothing changed: the saved design is the one opened, every dimension
    # shows what it did.
    check(comparable(saved(held)) == comparable(saved(joined)),
          "the held update changed the design")
    opened = Opened(session, "project/v3/held.mitcad")
    check({k: v[:2] for k, v in values_of(opened).items()} == {k: v[:2] for k, v in before.items()},
          "the held update changed the drawing's dimensions")
    opened.close()
    print("ok   preview and hold: the second hole's dimension alone listed, nothing changed")
    gone = os.path.join(folders["v3"], "gone.mitcad")
    cli.run("gone", [{"cmd": "update_link", "component": "Brace", "base": folders["v3"]}],
            opened=joined, save=gone)
    opened = Opened(session, "project/v3/gone.mitcad")
    left = values_of(opened)
    opened.close()
    session.close()
    picks_gone = drawing_picks(gone)
    for id_, (broken, _, shown) in sorted(left.items()):
        if id_ == 3:
            check(broken and ":replaced(" in picks_gone.get(id_, ""),
                  f"the second hole's dimension is not broken with the hole gone: {shown}; "
                  f"picks {picks_gone.get(id_)}")
        else:
            check(not broken, f"annotation {id_} is broken by the second hole's going: {shown}")
    print("ok   the second hole gone: its dimension broken and marked, the others kept")
    return 0


if __name__ == "__main__":
    sys.exit(main())
