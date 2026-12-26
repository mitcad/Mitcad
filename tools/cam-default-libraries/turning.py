#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# MitCad's default lathe tool library: turning-metric.csv ->
# resources/cam/tools/mitcad-turning-metric.json. Every tool is put on a lathe
# without live tools by MitCad itself, which reads the ISO insert and holder codes
# (angles, hand, nose radius), and is read back. Lathe tools have no speeds: a turning operation has its own.
# python3 turning.py [mitcad-cli] (needs a built mitcad-cli: tools/cli).
# Tool ids never change: machines keep their links.
import csv, json, os, subprocess, sys, tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
CLI = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "build/rel/tools/cli/mitcad-cli")
# MitCad's own numbers, never a shop's library: an empty one.
os.environ["MITCAD_CAM_LIBRARY_DIR"] = tempfile.mkdtemp()
os.environ["MITCAD_DEFAULT_TOOL_LIBRARIES"] = "0"
proc = subprocess.Popen([CLI, "mcp", "--workspace", HERE], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                        stderr=subprocess.DEVNULL, text=True, cwd=HERE)
calls = 0


def call(method, params):
    global calls
    calls += 1
    proc.stdin.write(json.dumps({"jsonrpc": "2.0", "id": calls, "method": method, "params": params}) + "\n")
    proc.stdin.flush()
    while True:
        r = json.loads(proc.stdout.readline())
        if r.get("id") == calls:
            return r


def tool(name, **args):
    answer = call("tools/call", {"name": name, "arguments": args})
    res = answer.get("result", {})
    if "error" in answer or res.get("isError"):
        sys.exit(f"{args}: {json.dumps(answer)[:600]}")
    v = res.get("structuredContent")
    if v is None:
        v = json.loads(res["content"][0]["text"])
    return v["result"] if isinstance(v, dict) and isinstance(v.get("result"), dict) else v


def shape(r):
    kind = r["kind"]
    s = {"kind": kind}
    if kind in ("turning", "boring"):
        # Left out when the insert code gives it (checked below).
        if not r["insert"] or r["insert"][0] == "W":
            s["nose_radius"] = float(r["nose_radius"])
    elif kind == "grooving":
        s.update(width=float(r["width"]), nose_radius=float(r["nose_radius"]), inside=r["inside"] == "yes")
    elif kind == "parting":
        s["width"] = float(r["width"])
    elif kind == "threading":
        s.update(angle=float(r["angle"]), inside=r["inside"] == "yes")
        if r["tip_radius"]:
            s["tip_radius"] = float(r["tip_radius"])
    else:  # drill, spot_drill (a centre drill, its body's size): on the spindle's axis
        s["point_angle"] = float(r["angle"])
    return s


call("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                    "clientInfo": {"name": "default-libraries", "version": "1"}})
proc.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
proc.stdin.flush()
doc = tool("document_create").get("document")
run = lambda **c: tool("model_command", document=doc, command=c)
run(cmd="cam_machine_put", machine={"id": "lathe", "machine": {
    "name": "Lathe", "controller": "linuxcnc_turning",
    "travel": {"min": [-5, 0, -1000], "max": [200, 0, 200]},
    "spindle": {"min_rpm": 0, "max_rpm": 3000, "spin_up_seconds": 0, "nose_diameter": 0, "nose_length": 0},
    "max_feed": 5000, "rapid_feed": 10000,
    "lathe": {"turret_stations": 99, "chuck_diameter": 200, "chuck_length": 80}}})
hands = {"R": "right", "L": "left"}
rows = list(csv.DictReader(open(f"{HERE}/turning-metric.csv")))
for number, r in enumerate(rows, 1):
    codes = "; ".join(x for x in (r["holder"], r["insert"]) if x)
    notes = [r["family"]] + ([r["note"]] if r["note"] else [])
    if r["min_bore"]:
        notes.append(f'smallest bore {r["min_bore"]} mm')
    # The check column names the source the sizes were compared with; "?" and
    # the reason where none was found.
    if r["check"].startswith("?"):
        notes.append("sizes are typical: check against your tool")
    elif r["check"]:
        notes.append("overhang is typical: set it as you clamp the tool")
    t = {"number": number, "name": r["name"], "shape": shape(r), "diameter": float(r["D"]),
         "flute_length": float(r["deepest_cut"]), "length": float(r["overhang"]),
         "catalog": {"vendor": "", "part_number": codes, "notes": "; ".join(notes)}}
    if "drill" in r["kind"]:
        t["shank_diameter"] = float(r["shank"])
    if r["kind"] in ("turning", "boring") and r["insert"]:
        t["insert"] = {"insert": r["insert"], "holder": r["holder"]}
        if r["insert"][0] == "W":
            # A trigon's code is not read by MitCad yet: its 80 degree corner
            # in a 95 degree (L style) holder, the codes in the name.
            assert r["holder"][2] == "L", r["name"]
            t["insert"] = {"tip_angle": 80, "approach_angle": 95, "hand": hands[r["hand"]]}
    run(cmd="cam_tool_put", machine="lathe", tool=t)
machines = tool("model_query", document=doc, query={"query": "cam_machines"})["machines"]
kept = [{"id": "t-" + r["id"], "version": 1, "tool": dict(t, number=0)}
        for r, t in zip(rows, machines[0]["tools"]["tools"], strict=True)]
for r, k in zip(rows, kept):
    t = k["tool"]
    assert t["name"] == r["name"]
    if "insert" in t:
        # The codes say what the table says.
        assert abs(t["shape"]["nose_radius"] - float(r["nose_radius"])) < 1e-9, r["name"]
        assert t["insert"].get("hand", "right") == hands[r["hand"]], r["name"]
        print(f'{r["name"]}: tip {t["insert"]["tip_angle"]:g}, approach {t["insert"]["approach_angle"]:g}, '
              f'{t["insert"].get("hand")}')
with open(f"{ROOT}/resources/cam/tools/mitcad-turning-metric.json", "w") as f:
    json.dump({"format": "mitcad-cam-tool-library", "version": 1, "name": "Turning (metric)", "tools": kept},
              f, indent=2, ensure_ascii=False)
    f.write("\n")
print(len(kept), "tools")
