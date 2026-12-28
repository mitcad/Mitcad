#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
# MitCad's default tool libraries: the CSVs here -> resources/cam/tools, each tool
# with the calculator's speeds per milling material for a 10,000 rpm,
# 7.5 kW, 16,500 mm/min machine (rigidity medium). python3 libraries.py [mitcad-cli]
# (needs a built mitcad-cli: tools/cli). Tool ids never change: machines keep their links.
import csv, json, sys, os, tempfile
import subprocess

import earlier

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
CLI = sys.argv[1] if len(sys.argv) > 1 else os.path.join(ROOT, "build/rel/tools/cli/mitcad-cli")
# MitCad's own numbers, never a shop's cutting data file: an empty library.
os.environ["MITCAD_CAM_LIBRARY_DIR"] = tempfile.mkdtemp()
proc = subprocess.Popen([CLI, "mcp", "--workspace", HERE], stdin=subprocess.PIPE, stdout=subprocess.PIPE,
                        stderr=subprocess.DEVNULL, text=True, cwd=HERE)
calls = 0


def call(method, params=None):
    global calls
    calls += 1
    proc.stdin.write(json.dumps({"jsonrpc": "2.0", "id": calls, "method": method, "params": params or {}}) + "\n")
    proc.stdin.flush()
    while True:
        r = json.loads(proc.stdout.readline())
        if r.get("id") == calls:
            return r


def tool(name, **args):
    res = call("tools/call", {"name": name, "arguments": args}).get("result", {})
    v = res.get("structuredContent")
    if v is None:
        v = json.loads(res.get("content", [{}])[0].get("text", "{}"))
    return v["result"] if isinstance(v, dict) and isinstance(v.get("result"), dict) else v


call("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                    "clientInfo": {"name": "default-libraries", "version": "1"}})
proc.stdin.write(json.dumps({"jsonrpc": "2.0", "method": "notifications/initialized"}) + "\n")
proc.stdin.flush()
SRC = HERE
OUT = os.path.join(ROOT, "resources/cam/tools")
MATERIALS = ["steel_1040", "steel_4140", "stainless_304", "stainless_316",
             "aluminium_6061", "aluminium_7075", "brass_c360", "plastic",
             "titanium_6al4v", "cast_iron_gray"]
MACHINE = {"min_rpm": 0, "max_rpm": 10000, "max_feed": 16500, "power_kw": 7.5, "rigidity": "medium"}
NOTE = "Speeds for a 10,000 rpm, 7.5 kW 40-taper machining centre: recalculate for your machine."
h = tool("document_create").get("document")

def num(v):
    f = float(v)
    return int(f) if f == int(f) else f

def shape(kind, params):
    s = {"kind": kind}
    for part in filter(None, (p.strip() for p in params.split(";"))):
        if "=" not in part:
            s[part] = True  # a flag: forming
            continue
        k, v = part.split("=")
        s[k.strip()] = num(v)
    return s

problems = []
for name, title, lib_id in [("milling-metric", "Milling (metric)", "mitcad-milling-metric"),
                            ("drills-metric", "Drills (metric)", "mitcad-drills-metric")]:
    tools = []
    for r in csv.DictReader(open(f"{SRC}/{name}.csv")):
        t = {"number": 0, "name": r["name"], "shape": shape(r["kind"], r["params"]),
             "diameter": num(r["D"]), "flute_length": num(r["flute"]),
             "length": num(r["stickout"])}
        if r["shank"] and float(r["shank"]) > 0:
            t["shank_diameter"] = num(r["shank"])
        if r["flutes"] and int(float(r["flutes"])) > 0:
            t["flutes"] = int(float(r["flutes"]))
        if r["tool_material"]:
            t["tool_material"] = r["tool_material"]
        notes = "; ".join(x for x in [r["family"], r["note"]] if x)
        if r["check"].strip() == "?":
            notes += ". Sizes are typical: check against your tool."
        size = f'{r["D"]} x {r["flute"]} x {r["shank"]} x {r["OAL"]}' if float(r["OAL"] or 0) > 0 else ""
        t["catalog"] = {"vendor": "", "part_number": size, "notes": notes + " " + NOTE}
        rows = []
        if r["kind"] != "probe":
            for m in MATERIALS:
                a = tool("model_query", document=h, query={"query": "cam_cutting_calculate",
                         "material": m, "tool": dict(t, number=1), "machine": MACHINE})
                row = a.get("row") if isinstance(a, dict) else None
                if row and row.get("spindle_rpm"):
                    rows.append({"material": m, "spindle_rpm": round(row["spindle_rpm"]),
                                 "feed": round(row["feed"]), "plunge_feed": round(row["plunge_feed"])})
                else:
                    problems.append(f'{r["id"]} {m}: {str(a)[:120]}')
        if rows:
            t["cutting_data"] = rows
            plain = next((x for x in rows if x["material"] == "steel_1040"), rows[0])
            t["cutting"] = {k: plain[k] for k in ("spindle_rpm", "feed", "plunge_feed")}
        tools.append({"id": "t-" + r["id"], "version": 1, "tool": t})
    earlier.keep(f"{OUT}/{lib_id}.json", tools)
    with open(f"{OUT}/{lib_id}.json", "w") as f:
        json.dump({"format": "mitcad-cam-tool-library", "version": 1, "name": title, "tools": tools},
                  f, indent=2, ensure_ascii=False)
        f.write("\n")
    print(lib_id, len(tools), "tools")
print(len(problems), "problems")
for p_ in problems[:40]: print(" ", p_)
