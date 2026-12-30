# SPDX-License-Identifier: MIT
"""Update Link keeps joints on the faces of a linked part that gains faces
(mitcad#3087, GitHub mitcad/Mitcad#1055), on a reported sheet metal design
(never committed).

The design, found under MITCAD_MITCAD_REPORTED by its content id (the first
8 hex digits of its SHA-256), is a sheet metal bracket in its Component1: a
100 x 10 face, 1 mm thick, with a 90 degree flange of 10 mm along each long
side. In a new project in the work folder it is copied into `v1/`, and a
copy with a third flange along a short side (the edit of the report) is
saved into `v2/` by `mitcad-cli run`.

A new design (`mitcad-cli run`) links the bracket of `v1/`, grounds it and
joins small cylinders (BlockA, BlockB, BlockC) rigidly with their bottoms
onto faces of the linked body, then saves itself; `mitcad-cli run` opens it
again and runs Update Link with `v2/` as the folder the link is followed
from (`update_link` with `base`), so the link takes the flanged bracket, and
saves the result. The faces come from a probe made the same way without
joints, read with `mitcad-cli mcp` (read only, links not refreshed): the
linked body's planar faces before and after (their middles and normals as
`measure` gives them, their areas and boxes):

- BlockA: the face of the highest number that the new body lists under
  another number, unchanged (before the fix the joint resolved the old
  number to another face, and every part joined to the grounded bracket
  moved);
- BlockB, when there is one: a face the flange changes (its area or box)
  but keeps, its middle and normal the same, so the joint's frame;
- BlockC, when there is one: a face whose plane the new body no longer
  has: the joint stays, marked as broken, and does not hold.

Read with `mitcad-cli mcp` before and after Update Link, the joints of
BlockA and BlockB hold with the same frame on the bracket and the blocks
are where they were (their placed boxes), and the joints name the faces the
new body has there; the joint of BlockC names a face that no face is and
does not hold. Skipped when the design is not there.

  python3 link-flange-faces-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import queue
import shutil
import subprocess
import sys
import threading

import test_time_scale

DESIGN = "433c0f95"  # the reported sheet metal bracket
SKIP = "link flange faces reported: skipped"
TIMEOUT = test_time_scale.limit(600)
PROTOCOL = "2025-11-25"

SAME = 1e-6  # mm, mm2 (relative above 1): the same face, read twice
PLACE = 1e-5  # mm: a frame or a box that stays where it was
PLANE = 0.01  # mm: on the same plane

BLOCKS = (("BlockA", 200), ("BlockB", 300), ("BlockC", 400))


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_design():
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    if not reported or not os.path.isdir(reported):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED is not set)")
        return None
    for root, _, files in sorted(os.walk(reported)):
        for name in sorted(files):
            if not name.endswith(".mitcad"):
                continue
            path = os.path.join(root, name)
            with open(path, "rb") as f:
                if content_id(f.read()) == DESIGN:
                    return path
    print(f"{SKIP} (no design {DESIGN} in {reported})")
    return None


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

    def run(self, name, steps, opened=None, save=None):
        script = os.path.join(self.work, f"{name}.json")
        with open(script, "w", encoding="utf-8") as f:
            json.dump(steps, f, indent=1)
        args = ["run", script]
        if opened:
            args += ["--open", opened]
        if save:
            args += ["--save", save]
        return self.call(args, name)


class Session:
    """mitcad-cli mcp over stdin and stdout, a reader thread for timeouts."""

    def __init__(self, cli, workspace):
        self.stderr = open(os.path.join(workspace, "mcp-stderr.txt"), "wb")
        self.process = subprocess.Popen([cli, "mcp", "--workspace", workspace, "--read-only"],
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=self.stderr)
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self.read, daemon=True).start()
        self.request("initialize", {"protocolVersion": PROTOCOL, "capabilities": {},
                                    "clientInfo": {"name": "mitcad-link-flange-faces-test",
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


def near(a, b, tolerance):
    return all(abs(x - y) <= tolerance * max(1.0, abs(y)) for x, y in zip(a, b))


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


def planar_faces(opened, feature, body):
    """The planar faces of the linked body by their numbers: middle and
    normal (`measure`), area and box (`faces`)."""
    prefix = f"{feature}:import("
    faces = {}
    for face in opened.query({"query": "faces", "body": body, "geometry": True, "most": 100000}):
        if face.get("surface") != "plane":
            continue
        name = next((n for n in face["names"] if n.startswith(prefix) and n.endswith(")")), None)
        if name is None:
            continue
        number = int(name[len(prefix):-1])
        measured = opened.query({"query": "measure", "a": {"body": body, "face": name}})["a"]
        plane = measured.get("plane")
        check(plane is not None, f"{opened.path}: {name} measures without a plane: {measured}")
        box = face.get("bbox") or {}
        faces[number] = {
            "name": name,
            "middle": plane["origin"],
            "normal": plane["normal"],
            "area": face["area"],
            "box": (box.get("min") or []) + (box.get("max") or []),
        }
    check(faces, f"{opened.path}: {body} has no planar faces named {prefix}...)")
    return faces


def same_frame(a, b):
    return near(a["middle"], b["middle"], SAME) and near(a["normal"], b["normal"], SAME)


def same_face(a, b):
    return same_frame(a, b) and near([a["area"]], [b["area"]], SAME) and near(a["box"], b["box"], SAME)


def same_plane(a, b):
    offset = [m - n for m, n in zip(a["middle"], b["middle"])]
    return near(a["normal"], b["normal"], SAME) and abs(dot(offset, a["normal"])) <= PLANE


def choose_faces(before, after):
    """The faces to join to: one renumbered, one changed but kept, one
    gone (the last two None when the new body has none)."""
    renumbered = [j for j, face in before.items()
                  if not (j in after and same_face(face, after[j]))
                  and any(k != j and same_face(face, other) for k, other in after.items())]
    check(renumbered, "no planar face of the bracket is listed under another number once it has "
                      "the third flange, so the case of the report cannot be made: "
                      f"before {sorted(before)}, after {sorted(after)}")
    moved = max(renumbered)
    changed = [j for j, face in before.items()
               if j != moved
               and not any(same_face(face, other) for other in after.values())
               and any(same_frame(face, other) for other in after.values())]
    changed = max(changed, key=lambda j: before[j]["area"]) if changed else None
    gone = [j for j, face in before.items()
            if j not in (moved, changed) and not any(same_plane(face, other)
                                                     for other in after.values())]
    gone = min(gone) if gone else None
    return moved, changed, gone


def linked(holder):
    """The linked bracket's base feature and the blocks' features, by the
    saved design."""
    with open(holder, encoding="utf-8") as f:
        design = json.load(f)
    components = design.get("components", [])
    feature = next((c["link"]["feature"] for c in components
                    if c.get("name") == "Bracket" and isinstance(c.get("link"), dict)), None)
    check(feature is not None, f"{holder}: no linked component Bracket in {components}")
    names = {c["uid"]: c.get("name") for c in components}
    blocks = {names.get(f.get("component")): f["uid"] for f in design.get("features", [])
              if f.get("type") == "cylinder"}
    check(all(name in blocks for name, _ in BLOCKS), f"{holder}: the blocks' features are {blocks}")
    return feature, blocks


def setup(bracket, base):
    """The new design: the bracket linked and grounded, the three blocks."""
    steps = [
        {"cmd": "insert_component", "path": bracket, "base": base, "name": "Bracket"},
        {"cmd": "ground_occurrence", "occurrence": "Bracket:1"},
    ]
    for name, z in BLOCKS:
        steps += [
            {"cmd": "activate_component", "component": "Root"},
            {"cmd": "create_component", "name": name, "transform": {"translation": [0, 0, z]}},
            {"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
                                           "diameter": 4, "height": 3,
                                           "operation": "new_body"}},
        ]
    steps.append({"cmd": "activate_component", "component": "Root"})
    return steps


def joint_faces(path):
    """Each joint's face on the bracket (side b), by the saved design."""
    with open(path, encoding="utf-8") as f:
        design = json.load(f)
    return {f["name"]: f["b"]["geometry"].get("face") for f in design.get("features", [])
            if f.get("type") == "joint"}


def state(opened):
    """Per joint its row of the joints query, per block its placed box."""
    joints = {j["name"]: j for j in opened.query({"query": "joints"})["joints"]}
    boxes = {}
    for instance in opened.query({"query": "instances", "properties": True}):
        occurrence = instance.get("occurrence", "")
        if occurrence.split(":")[0] in dict(BLOCKS):
            box = instance["bbox"]
            boxes[occurrence.split(":")[0]] = box["min"] + box["max"]
    return joints, boxes


def frame_of(joint):
    frame = (joint.get("frames") or {}).get("b") or {}
    return frame.get("origin", []) + frame.get("z_axis", []) + frame.get("x_axis", [])


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    design = find_design()
    if design is None:
        return 0
    work = os.path.abspath(args.work)
    shutil.rmtree(work, ignore_errors=True)
    os.makedirs(work)
    cli = Cli(args.cli, work)
    project = os.path.join(work, "project")
    cli.call(["project", "init", project, "--no-history"], "project init")
    v1 = os.path.join(project, "v1")
    v2 = os.path.join(project, "v2")
    os.makedirs(v1)
    os.makedirs(v2)
    shutil.copyfile(design, os.path.join(v1, "bracket.mitcad"))

    # The bracket with a third flange, along the short side at x = 100.
    cli.run("flange", [
        {"cmd": "add_feature", "name": "SheetFlange3", "def": {
            "type": "sheet_flange", "body": "F8.b0",
            "boundary": {"panel": {"feature": "F8", "slot": 0},
                         "curve": {"type": "sketch", "sketch": "F6", "segment": "c2[c1,c3]"}},
            "angle": "90 deg", "length": {"mode": "inner", "value": 10},
            "position": "outside"}},
        {"expect": {"feature": "SheetFlange3", "status": "ok"}},
        {"expect": {"bodies": 1}},
    ], opened=os.path.join(v1, "bracket.mitcad"), save=os.path.join(v2, "bracket.mitcad"))

    # The probe: the linked body's faces before and after Update Link.
    bracket = os.path.join(v1, "bracket.mitcad")
    cli.run("probe", setup(bracket, v1), save=os.path.join(v1, "probe.mitcad"))
    cli.run("probe-update", [{"cmd": "update_link", "component": "Bracket", "base": v2}],
            opened=os.path.join(v1, "probe.mitcad"), save=os.path.join(v2, "probe.mitcad"))
    feature, blocks = linked(os.path.join(v1, "probe.mitcad"))
    body = f"{feature}.b0"
    session = Session(args.cli, work)
    opened = Opened(session, "project/v1/probe.mitcad")
    before = planar_faces(opened, feature, body)
    opened.close()
    opened = Opened(session, "project/v2/probe.mitcad")
    after = planar_faces(opened, feature, body)
    opened.close()
    moved, changed, gone = choose_faces(before, after)
    print(f"ok   the linked body's planar faces: {len(before)} before, {len(after)} after; "
          f"BlockA on {before[moved]['name']} (renumbered)"
          + (f", BlockB on {before[changed]['name']} (changed, kept)" if changed is not None else
             ", no face changed but kept with its frame")
          + (f", BlockC on {before[gone]['name']} (gone)" if gone is not None else
             ", no face gone with its plane"))

    # The design with the joints, then Update Link.
    cases = [("BlockA", "OnRenumbered", moved), ("BlockB", "OnChanged", changed),
             ("BlockC", "OnGone", gone)]
    cases = [(block, joint, face) for block, joint, face in cases if face is not None]
    steps = setup(bracket, v1)
    for block, joint, face in cases:
        steps.append({"cmd": "add_joint", "kind": "rigid", "flip": True, "name": joint,
                      "a": {"occurrence": f"{block}:1",
                            "geometry": {"body": f"{blocks[block]}.b0",
                                         "face": f"{blocks[block]}:bottom"}},
                      "b": {"occurrence": "Bracket:1",
                            "geometry": {"body": body, "face": before[face]["name"]}}})
    steps.append({"expect": {"query": {"query": "joints"}, "result": {"joints": [
        {"name": joint, "state": "placed", "solved": True} for _, joint, _ in cases]}}})
    cli.run("joined", steps, save=os.path.join(v1, "joined.mitcad"))
    cli.run("update", [{"cmd": "update_link", "component": "Bracket", "base": v2}],
            opened=os.path.join(v1, "joined.mitcad"), save=os.path.join(v2, "updated.mitcad"))

    opened = Opened(session, "project/v1/joined.mitcad")
    joints_before, boxes_before = state(opened)
    opened.close()
    opened = Opened(session, "project/v2/updated.mitcad")
    joints_after, boxes_after = state(opened)
    opened.close()
    session.close()
    faces_after = joint_faces(os.path.join(v2, "updated.mitcad"))

    for block, joint, face in cases:
        old, new = joints_before.get(joint), joints_after.get(joint)
        check(old is not None and new is not None, f"{joint} is not in the joints query")
        if face == gone:
            check(":replaced(" in (faces_after.get(joint) or ""),
                  f"{joint}: its face {before[face]['name']} is gone from the bracket, yet the "
                  f"joint names {faces_after.get(joint)}")
            check(not new.get("solved"), f"{joint} holds on a face that is gone: {new}")
            print(f"ok   {joint}: its face is gone; the joint stays, marked, and does not hold")
            continue
        check(new.get("state") == "placed" and new.get("solved"),
              f"{joint} does not hold after Update Link: {new}")
        check(near(frame_of(new), frame_of(old), PLACE) and frame_of(old),
              f"{joint}: its frame on the bracket moved from {frame_of(old)} to {frame_of(new)} "
              f"(its face {before[face]['name']} is now named {faces_after.get(joint)})")
        check(near(boxes_after.get(block, []), boxes_before.get(block, []), PLACE)
              and boxes_before.get(block),
              f"{block} moved from {boxes_before.get(block)} to {boxes_after.get(block)}")
        renamed = faces_after.get(joint)
        check(renamed in {f["name"] for f in after.values() if same_frame(f, before[face])},
              f"{joint} names {renamed}, not the face at its place")
        print(f"ok   {joint}: {before[face]['name']} is {renamed} after Update Link; the frame "
              f"and {block} stay where they were")
    return 0


if __name__ == "__main__":
    sys.exit(main())
