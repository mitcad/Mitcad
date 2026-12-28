# SPDX-License-Identifier: MIT
"""model_export without bodies writes the bodies the design shows
(mitcad#5702, GitHub #1788), through `mitcad-cli mcp` on the real kernel.

1. The reported case: two disjoint 10 x 10 x 5 boxes (F2.b0 at x 0 to 10,
   F4.b0 at x 20 to 30), F4.b0 hidden with set_body_visible. Its bodies
   query says visible false. A plain 3MF, a 3MF for Bambu Studio and an
   STL without bodies each answer bodies ["F2.b0"] and hold one box in
   the file (the STL's at x 0 to 10); an STL and a 3MF on the print bed
   too, the STL's box, 7 mm over the plate in the design, on it and over its
   centre. "bodies": [] writes both boxes (as before); a hidden body listed is
   written alone.
2. The painted case: Print Regions in paint mode on a box hides the box
   and makes the painted mesh. With PLA chosen for the mesh (a print
   project, so each colour prints with a filament of its own), a 3MF for
   Bambu Studio without bodies writes the painted mesh alone with
   filaments [1, 2] (the reported file had the hidden source beside it,
   filaments [1, 1, 2]).
3. Hidden parents, repeated placements and Isolate: the first box made a
   component placed twice (the copy 20 mm along y). The copy hidden: the
   STL has both boxes, the first at its shown placement only ("bodies": []
   too: every body, each at its shown placements, as the export always
   wrote them). The copy isolated: that placement alone; "bodies": []
   leaves the isolation aside and writes both placements. Both
   occurrences and the second box hidden: nothing is shown, and an STL or
   a 3MF is refused, an existing file kept as it was even with overwrite
   and no new file made; a hidden body listed is still written. A print
   plate holding a hidden body still writes it.
4. A Display State chosen (mitcad#6142, GitHub #1871): two tubes, the
   state One saved while F2.b0 was hidden, F2.b0 shown again. An STL, a
   3MF and a STEP file with "display_state": "One" hold F1.b0 alone;
   both bodies are still shown and no undo step is made. A state the
   design does not have, and a state with bodies, plates or plate, are
   refused with no file made. Without a state both tubes are written.

  python3 mcp-export-visible-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import queue
import struct
import subprocess
import sys
import tempfile
import threading
import zipfile
from xml.etree import ElementTree

import test_time_scale

TIMEOUT = test_time_scale.limit(120)
PROTOCOL = "2025-11-25"
REGION = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"
# The reporter's model_command array (GitHub #1788), as given.
REPORTED = [
    {"cmd": "sketch.create", "name": "A", "plane": "xy"},
    {"cmd": "sketch.rectangle", "sketch": "F1", "mode": "two_point", "a": [0, 0], "b": [10, 10]},
    {"cmd": "add_feature", "name": "AX", "def": {
        "type": "extrude", "profiles": [{"sketch": "F1", "region": REGION}],
        "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
    {"cmd": "sketch.create", "name": "B", "plane": "xy"},
    {"cmd": "sketch.rectangle", "sketch": "F3", "mode": "two_point", "a": [20, 0], "b": [30, 10]},
    {"cmd": "add_feature", "name": "BX", "def": {
        "type": "extrude", "profiles": [{"sketch": "F3", "region": REGION}],
        "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
    {"cmd": "set_body_visible", "uid": "F4.b0", "visible": False},
]
# The reporter's model_command array (GitHub #1871), as given.
STATES = [
    {"cmd": "add_feature", "name": "T1", "def": {
        "type": "tube", "plane": "xy", "center": [0, 0], "diameter": 20, "inner_diameter": 16,
        "height": 30, "operation": "new_body"}},
    {"cmd": "add_feature", "name": "T2", "def": {
        "type": "tube", "plane": "xy", "center": [40, 0], "diameter": 20, "inner_diameter": 16,
        "height": 30, "operation": "new_body"}},
    {"cmd": "set_body_visible", "uid": "F2.b0", "visible": False},
    {"cmd": "add_display_state", "name": "One"},
    {"cmd": "set_body_visible", "uid": "F2.b0", "visible": True},
]
NEAR = 1e-3


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)
    print(f"ok   {message}")


class Session:
    """mitcad-cli mcp over stdin and stdout, a reader thread for timeouts."""

    def __init__(self, cli_path, workspace):
        self.stderr = open(os.path.join(workspace, "mcp-stderr.txt"), "wb")
        self.process = subprocess.Popen([cli_path, "mcp", "--workspace", workspace],
                                        stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                                        stderr=self.stderr)
        self.messages = queue.Queue()
        self.next_id = 0
        threading.Thread(target=self.read, daemon=True).start()
        self.request("initialize", {"protocolVersion": PROTOCOL, "capabilities": {},
                                    "clientInfo": {"name": "mitcad-export-visible-test",
                                                   "version": "1"}})
        message = {"jsonrpc": "2.0", "method": "notifications/initialized"}
        self.process.stdin.write(json.dumps(message).encode("utf-8") + b"\n")
        self.process.stdin.flush()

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

    def try_tool(self, name, arguments):
        result = self.request("tools/call", {"name": name, "arguments": arguments})
        return bool(result.get("isError")), result.get("structuredContent", {})

    def tool(self, name, arguments):
        failed, content = self.try_tool(name, arguments)
        if failed:
            fail(f"{name} {json.dumps(arguments)[:600]}: {content}")
        return content

    def close(self):
        self.process.stdin.close()
        self.process.wait(timeout=TIMEOUT)
        self.stderr.close()


def native(value):
    return json.loads(value) if isinstance(value, str) else value


class Design:
    """One document of the session, exporting into the workspace."""

    def __init__(self, session, workspace):
        self.session = session
        self.workspace = workspace
        self.document = session.tool("document_create", {})["document"]

    def command(self, command):
        return native(self.session.tool("model_command", {"document": self.document,
                                                          "command": command,
                                                          "hints": False})["result"])

    def query(self, request):
        return native(self.session.tool("model_query", {"document": self.document,
                                                        "query": request})["result"])

    def visible(self):
        # The bodies query lists "visible": false for a hidden body only.
        return {b["uid"]: b.get("visible", True) for b in self.query({"query": "bodies"})}

    def arguments(self, path, fmt, extra):
        arguments = {"document": self.document, "path": path, "format": fmt, "overwrite": True}
        arguments.update(extra)
        return arguments

    def export(self, path, fmt, **extra):
        """The export command's result."""
        return native(self.session.tool("model_export",
                                        self.arguments(path, fmt, extra))["result"])

    def refused(self, path, fmt, **extra):
        """The refusal's text."""
        failed, content = self.session.try_tool("model_export", self.arguments(path, fmt, extra))
        if not failed:
            fail(f"model_export {path} {extra} was not refused: {content}")
        return json.dumps(content)

    def file(self, name):
        return os.path.join(self.workspace, name)


def stl_points(path):
    """The vertices of an STL file, binary or ASCII, and its triangles."""
    with open(path, "rb") as f:
        data = f.read()
    if len(data) >= 84:
        count = struct.unpack_from("<I", data, 80)[0]
        if 84 + 50 * count == len(data):
            points = []
            for i in range(count):
                values = struct.unpack_from("<12f", data, 84 + 50 * i)
                points += [values[3:6], values[6:9], values[9:12]]
            return points, count
    lines = data.decode("ascii", "replace").splitlines()
    points = [tuple(float(x) for x in line.split()[1:4])
              for line in lines if line.strip().startswith("vertex")]
    return points, len(points) // 3


def stl_box(path):
    points, triangles = stl_points(path)
    if not points:
        fail(f"{path} holds no triangles")
    low = [min(p[i] for p in points) for i in range(3)]
    high = [max(p[i] for p in points) for i in range(3)]
    return low, high, triangles


def near(a, b):
    return all(abs(x - y) <= NEAR for x, y in zip(a, b))


def three_mf_meshes(path):
    """The meshes of a 3MF file's models (each body's part one)."""
    meshes = 0
    with zipfile.ZipFile(path) as package:
        for name in package.namelist():
            if name.lower().endswith(".model"):
                root = ElementTree.fromstring(package.read(name))
                meshes += sum(1 for e in root.iter() if e.tag.split("}")[-1] == "mesh")
    return meshes


def reported(session, workspace):
    print("--- 1. The reported two boxes, the second hidden")
    design = Design(session, workspace)
    design.command(REPORTED)
    check(design.visible() == {"F2.b0": True, "F4.b0": False},
          "the bodies query: F4.b0 is hidden")
    for name, fmt, extra in [("hidden-plain.3mf", "3mf", {}),
                             ("hidden-bambu.3mf", "3mf", {"dialect": "bambu_studio"}),
                             ("hidden.stl", "stl", {}),
                             ("bed.3mf", "3mf", {"on_bed": True})]:
        result = design.export(name, fmt, **extra)
        check(result["bodies"] == ["F2.b0"], f"{name}: bodies {result['bodies']} is the shown box")
        if fmt == "3mf":
            check(three_mf_meshes(design.file(name)) == 1, f"{name} holds one box")
    low, high, _ = stl_box(design.file("hidden.stl"))
    check(near(low, [0, 0, 0]) and near(high, [10, 10, 5]),
          f"hidden.stl is the box at x 0 to 10 alone: {low} {high}")
    # On the print bed: the same boxes 7 mm up, so that the box has to come
    # down, over the centre of the plate of 256 mm.
    lifted = Design(session, workspace)
    up = {"origin": [0, 0, 7], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}
    lifted.command([{"cmd": "add_feature", "def": {
        "type": "box", "plane": up, "corner": [x, 0], "length": 10, "width": 10, "height": 5,
        "operation": "new_body"}} for x in (0, 20)]
                   + [{"cmd": "set_body_visible", "uid": "F2.b0", "visible": False}])
    result = lifted.export("bed.stl", "stl", on_bed=True)
    check(result["bodies"] == ["F1.b0"], f"bed.stl: bodies {result['bodies']} is the shown box")
    low, high, _ = stl_box(lifted.file("bed.stl"))
    middle = [(low[i] + high[i]) / 2 for i in range(2)]
    check(abs(low[2]) <= NEAR and near(middle, [128, 128])
          and near(sorted(high[i] - low[i] for i in range(3)), [5, 10, 10]),
          f"bed.stl is that box on the bed, over its centre: {low} {high}")
    # Every body, as before, when asked for.
    result = design.export("all.stl", "stl", bodies=[])
    check(result["bodies"] == ["F2.b0", "F4.b0"], f"bodies [] writes both: {result['bodies']}")
    low, high, _ = stl_box(design.file("all.stl"))
    check(near(low, [0, 0, 0]) and near(high, [30, 10, 5]), f"all.stl holds both: {low} {high}")
    result = design.export("all.3mf", "3mf", bodies=[], dialect="bambu_studio")
    check(result["bodies"] == ["F2.b0", "F4.b0"] and three_mf_meshes(design.file("all.3mf")) == 2,
          "bodies [] writes both boxes into a slicer's 3MF")
    # A hidden body listed is written.
    result = design.export("listed.stl", "stl", bodies=["F4.b0"])
    check(result["bodies"] == ["F4.b0"], "a hidden body listed is written")
    low, high, _ = stl_box(design.file("listed.stl"))
    check(near(low, [20, 0, 0]) and near(high, [30, 10, 5]), f"listed.stl is that box: {low} {high}")
    # The other formats keep every body.
    result = design.export("all.step", "step")
    check(result["bodies"] == ["F2.b0", "F4.b0"], "a STEP file without bodies still holds both")


def painted(session, workspace):
    print("--- 2. Print Regions in paint mode hides its source")
    design = Design(session, workspace)
    design.command(REPORTED[:3])
    design.command({"cmd": "add_feature", "def": {
        "type": "print_regions", "body": "F2.b0",
        "regions": [{"color": [0.86, 0.16, 0.16], "picks": [{"height": {"from": 1, "to": 3}}]}]}})
    visible = design.visible()
    shown = [uid for uid, seen in visible.items() if seen]
    check(visible.get("F2.b0") is False and len(shown) == 1,
          f"the box is hidden, the painted mesh shown: {visible}")
    # A material chosen makes a print project, whose colours print with
    # filaments of their own; without one the file is geometry only, in
    # one filament.
    design.command({"cmd": "set_body_material", "uid": shown[0], "material": "pla"})
    result = design.export("painted.3mf", "3mf", dialect="bambu_studio")
    check(result["bodies"] == shown, f"the painted mesh alone: {result['bodies']}")
    check(result["delivery"] == "project", f"a print project: {result['delivery']}")
    check(result["filaments"] == [1, 2], f"its filaments: {result['filaments']}")
    check(three_mf_meshes(design.file("painted.3mf")) == 1, "painted.3mf holds one mesh")
    result = design.export("source-too.3mf", "3mf", dialect="bambu_studio", bodies=[])
    check(sorted(result["bodies"]) == sorted(visible), "bodies [] writes the source too")


def placements(session, workspace):
    print("--- 3. Hidden parents, repeated placements and Isolate")
    design = Design(session, workspace)
    design.command(REPORTED[:6])
    design.command({"cmd": "components_from_bodies", "bodies": ["F2.b0"]})
    first = [i["occurrence"] for i in design.query({"query": "instances"}) if i["body"] == "F2.b0"]
    check(len(first) == 1 and first[0], f"the first box is placed by its component: {first}")
    copied = design.command({"cmd": "copy_occurrence", "occurrence": first[0],
                             "transform": {"translation": [0, 20, 0]}})
    placed = [i for i in design.query({"query": "instances"}) if i["body"] == "F2.b0"]
    paths = [i["occurrence"] for i in placed]
    copies = [i for i in placed if i["occurrence"] != first[0]]
    check(len(copies) == 1, f"the copy places it again: {paths} ({copied})")
    copy = copies[0]["occurrence"]
    # set_isolation names an occurrence by its uids (O1/O4), not its name.
    uids = copies[0]["path"]
    copy_uids = uids if isinstance(uids, str) else "/".join(map(str, uids))
    check(copy_uids.startswith("O"), f"the copy's occurrence uids: {uids}")
    design.command({"cmd": "set_occurrence_visible", "occurrence": copy, "visible": False})
    result = design.export("shown.stl", "stl")
    check(result["bodies"] == ["F2.b0", "F4.b0"], f"both boxes are shown: {result['bodies']}")
    low, high, _ = stl_box(design.file("shown.stl"))
    check(near(low, [0, 0, 0]) and near(high, [30, 10, 5]),
          f"the first box at its shown placement only: {low} {high}")
    # Every body, each at its shown placements, as before: a hidden
    # placement of a body that has a shown one stays out without visible.
    result = design.export("every.stl", "stl", bodies=[])
    check(result["bodies"] == ["F2.b0", "F4.b0"], f"bodies [] writes both: {result['bodies']}")
    low, high, _ = stl_box(design.file("every.stl"))
    check(near(low, [0, 0, 0]) and near(high, [30, 10, 5]),
          f"bodies [] writes the shown placements: {low} {high}")
    # Isolate: the copy alone.
    design.command({"cmd": "set_occurrence_visible", "occurrence": copy, "visible": True})
    design.command({"cmd": "set_isolation", "items": [{"occurrence": copy_uids}]})
    for name, fmt in [("isolated.stl", "stl"), ("isolated.3mf", "3mf")]:
        result = design.export(name, fmt)
        check(result["bodies"] == ["F2.b0"], f"{name}: the isolated box alone: {result['bodies']}")
    low, high, _ = stl_box(design.file("isolated.stl"))
    check(near(low, [0, 20, 0]) and near(high, [10, 30, 5]),
          f"at the isolated placement: {low} {high}")
    # Listed bodies leave the isolation aside: both placements and both boxes.
    result = design.export("isolated-all.stl", "stl", bodies=[])
    check(result["bodies"] == ["F2.b0", "F4.b0"], f"bodies [] writes both: {result['bodies']}")
    low, high, _ = stl_box(design.file("isolated-all.stl"))
    check(near(low, [0, 0, 0]) and near(high, [30, 30, 5]),
          f"bodies [] writes every shown placement despite the isolation: {low} {high}")
    design.command({"cmd": "set_isolation", "items": []})
    # Nothing shown: both occurrences (the parents) and the second box hidden.
    for path in (first[0], copy):
        design.command({"cmd": "set_occurrence_visible", "occurrence": path, "visible": False})
    design.command({"cmd": "set_body_visible", "uid": "F4.b0", "visible": False})
    kept = design.file("kept.stl")
    with open(kept, "wb") as f:
        f.write(b"kept as it was")
    for name, fmt, extra in [("kept.stl", "stl", {}), ("none.stl", "stl", {}),
                             ("none.3mf", "3mf", {"dialect": "bambu_studio"}),
                             ("none-bed.3mf", "3mf", {"on_bed": True})]:
        error = design.refused(name, fmt, **extra)
        check("no visible bodies" in error, f"{name}: nothing shown is refused: {error}")
    with open(kept, "rb") as f:
        check(f.read() == b"kept as it was", "the existing file is kept as it was")
    for name in ("none.stl", "none.3mf", "none-bed.3mf"):
        check(not os.path.exists(design.file(name)), f"no {name} was made")
    result = design.export("hidden-listed.3mf", "3mf", bodies=["F4.b0"])
    check(result["bodies"] == ["F4.b0"], "a hidden body listed is still written")
    # A print plate writes the bodies it holds, hidden ones too.
    design.command([{"cmd": "add_print_plate", "name": "Kept"},
                    {"cmd": "place_on_plate", "plate": "Kept", "items": [{"body": "F4.b0"}]}])
    result = design.export("plate.3mf", "3mf", plate="Kept")
    check("F4.b0" in json.dumps(result),
          f"the plate writes its hidden body: {json.dumps(result)[:400]}")


def display_state(session, workspace):
    print("--- 4. The bodies a Display State shows, without applying it")
    design = Design(session, workspace)
    design.command(STATES)
    both = {"F1.b0": True, "F2.b0": True}
    check(design.visible() == both, "both tubes are shown")
    before = design.query({"query": "document"})
    for name, fmt in [("i.stl", "stl"), ("i.3mf", "3mf"), ("i.step", "step")]:
        result = design.export(name, fmt, display_state="One")
        check(result["bodies"] == ["F1.b0"], f"{name}: the state's tube alone: {result['bodies']}")
    low, high, _ = stl_box(design.file("i.stl"))
    # The first tube is at x -10 to 10, the second at x 30 to 50.
    check(low[0] < -9 and high[0] < 11, f"i.stl holds the first tube alone: {low} {high}")
    check(three_mf_meshes(design.file("i.3mf")) == 1, "i.3mf holds one tube")
    for name, extra, words in [
            ("unknown.3mf", {"display_state": "Two"}, "there is no display state Two"),
            ("with-bodies.3mf", {"display_state": "One", "bodies": ["F2.b0"]},
             "give the bodies or visible, not both"),
            ("with-every.3mf", {"display_state": "One", "bodies": []},
             "give bodies or display_state, not both")]:
        error = design.refused(name, "3mf", **extra)
        check(words in error, f"{name} is refused: {error}")
        check(not os.path.exists(design.file(name)), f"no {name} was made")
    check(design.visible() == both, "both tubes are still shown")
    after = design.query({"query": "document"})
    check(after["undo_depth"] == before["undo_depth"] and after["undo"] == before["undo"],
          f"no undo step was made: {after['undo_depth']} {after['undo']}")
    result = design.export("shown-both.stl", "stl")
    check(result["bodies"] == ["F1.b0", "F2.b0"], f"without a state both: {result['bodies']}")
    # The print plates write the bodies they hold.
    design.command([{"cmd": "add_print_plate", "name": "Kept"},
                    {"cmd": "place_on_plate", "plate": "Kept", "items": [{"body": "F2.b0"}]}])
    for name, extra in [("with-plate.3mf", {"plate": "Kept"}),
                        ("with-plates.3mf", {"plates": "one_file"})]:
        error = design.refused(name, "3mf", display_state="One", **extra)
        check("the print plates write the bodies they hold" in error,
              f"{name} is refused: {error}")
        check(not os.path.exists(design.file(name)), f"no {name} was made")


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True)
    ap.add_argument("--work", required=True)
    args = ap.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    # A workspace of this run's own: the refused exports must find no file.
    workspace = tempfile.mkdtemp(prefix="run-", dir=work)
    session = Session(args.cli, workspace)
    reported(session, workspace)
    painted(session, workspace)
    placements(session, workspace)
    display_state(session, workspace)
    session.close()
    print("PASS")


if __name__ == "__main__":
    main()
