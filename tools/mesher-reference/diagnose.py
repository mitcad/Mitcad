#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The analysis mesher's diagnosis of the stored reference bodies (mitcad#5585).

For each body of the reference folder's index.json (MITCAD_MESHER_REFERENCE,
see README.md), or those named, the command line's `simulation_mesh_body`
with `diagnose` at the reference's element size: what the size field asks of
the body (its sources apart, the faces asking for the smallest sizes and each
field's element count) and what a meshing run stopped after the given time
did, stage by stage. Each answer is kept as <work>/<name>.diagnosis.json; a
summary line per body is printed and written to <work>/diagnosis.tsv, with
(mitcad#5558) where the tetrahedralisation added points on the surface's
edges, the worst quality stage by stage and the worst element.

    python3 -I tools/mesher-reference/diagnose.py <mitcad-cli> <work folder>
        [--seconds S] [--size-only] [--surface] [--cases FILE] [name ...]

--seconds: the meshing run's time limit per body (default 120); --size-only:
no meshing run; --surface: the answer also holds the body's surface as the
volume mesher takes it, for core/tetmesh's example mesh_surface (mitcad#5558);
--cases: a file of names, one per line ('#' comments).
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys
import time


def read_names(path):
    names = []
    with open(path, encoding="utf-8") as f:
        for line in f:
            line = line.split("#", 1)[0].strip()
            if line:
                names.append(line.split()[0])
    return names


def sha256(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for block in iter(lambda: f.read(1 << 20), b""):
            h.update(block)
    return h.hexdigest()


def number(x):
    if x is None:
        return "-"
    if isinstance(x, float) and abs(x) >= 100:
        return "%.0f" % x
    if isinstance(x, float):
        return "%.3g" % x
    return str(x)


def estimate(e):
    if not e:
        return "-"
    text = "%.0f" % e.get("elements", 0)
    return (">=" + text) if e.get("at_least") else text


def sized(s):
    """The surface's points as given and as sized to the field."""
    if not s:
        return "-"
    text = "%s->%s" % (s.get("given_points", "-"), s.get("points", "-"))
    if "needles" in s:
        text += " needles %s->%s" % (s.get("given_needles", "-"), s.get("needles", "-"))
    return text + (" (stopped)" if s.get("stopped") else "")


def refused(r):
    """Why the sized surface's tetrahedralisation was refused, and where."""
    if not r:
        return "-"
    where = r.get("kind") or "-"
    if r.get("radius") is not None:
        where += " r%s" % number(r.get("radius"))
    if r.get("name") or r.get("face") is not None:
        where += " %s" % (r.get("name") or r.get("face"))
    return "%s; at %s (%s triangles, %s needles)" % (
        r.get("reason"), where, r.get("triangles"), r.get("needles"))


def steiner(s):
    """Where the tetrahedralisation added points on the surface's edges."""
    if not s:
        return "-"
    top = "; ".join(
        "%s%s %s %s+%s" % (
            f.get("kind"),
            "" if f.get("radius") is None else " r%s" % number(f.get("radius")),
            f.get("name") or f.get("face"),
            f.get("inside"), f.get("border"),
        )
        for f in s.get("faces", [])[:3]
    )
    return "%s (inside %s, between %s)%s" % (
        s.get("total"), s.get("inside"), s.get("between"), (": " + top) if top else "")


def stages(q):
    """The worst quality stage by stage, in the volume mesher's measure."""
    if not q:
        return "-"
    passes = q.get("improvement") or []
    shown = passes if len(passes) <= 3 else passes[:1] + ["..."] + passes[-1:]
    return "cdt %s (rr %s) > improvement %s > meshed %s (rr %s)" % (
        number(q.get("constrained")), number(q.get("constrained_radius_ratio")),
        ",".join(x if isinstance(x, str) else number(x) for x in shown) or "-",
        number(q.get("meshed")), number(q.get("meshed_radius_ratio")))


def worst(elements):
    """The worst element and where it lies."""
    if not elements:
        return "-"
    w = elements[0]
    faces = ",".join("%s %s" % (f.get("kind"), f.get("name") or f.get("face")) for f in w.get("faces", []))
    return "rr %s dihedral %s..%s edges %s size %s, %s boundary faces, %s boundary corners on %s" % (
        number(w.get("radius_ratio")), number(w.get("min_dihedral")), number(w.get("max_dihedral")),
        number(w.get("edge_ratio")), number(w.get("size_ratio")),
        w.get("boundary_faces"), w.get("boundary_corners"), faces or "-")


def summary(name, size, reference_elements, answer, seconds):
    """One tab-separated line and a few readable lines of a body's answer."""
    field = answer.get("size_field", {})
    run = answer.get("run") or {}
    mesh = run.get("mesh") or {}
    sources = {s["source"]: s for s in field.get("sources", [])}
    by = lambda key: next((s for k, s in sources.items() if k.startswith(key)), {})
    faces = field.get("driving_faces", [])
    top = "; ".join(
        "%s%s %s %s->%s adds %s" % (
            f.get("kind"),
            "" if f.get("radius") is None else " r%s" % number(f.get("radius")),
            f.get("name") or f.get("face"),
            f.get("source", "").split(" ")[0],
            number(f.get("smallest")),
            estimate(f.get("adds")),
        )
        for f in faces[:3]
    )
    phases = sorted(run.get("phases", []), key=lambda p: -p.get("seconds", 0))[:6]
    slow = "; ".join("%s %.1fs" % (p["stage"], p["seconds"]) for p in phases)
    row = [
        name, number(size), str(reference_elements),
        estimate(field.get("uniform")), estimate(field.get("field")),
        estimate(by("curvature of").get("estimate")), number(by("curvature of").get("smallest")),
        estimate(by("curvature estimated").get("estimate")), number(by("curvature estimated").get("smallest")),
        estimate(by("thin walls").get("estimate")), number(by("thin walls").get("smallest")),
        sized(field.get("surface", {}).get("sizing")),
        refused(field.get("constrained", {}).get("refused")),
        run.get("outcome", "-") + (" (%s)" % run["refused"] if run.get("refused") else ""),
        number(run.get("seconds")),
        number(run.get("constrained_tets")), number(mesh.get("elements")),
        ",".join(str(x) for x in mesh.get("size_ratios", [])),
        slow, top,
        steiner(run.get("steiner")), stages(run.get("quality")), worst(mesh.get("worst_elements")),
        "%.0f" % seconds,
        sizing_seconds(run.get("sizing_seconds")),
    ]
    return "\t".join(row)


def sizing_seconds(s):
    """The surface sizing's parts (mitcad#5585): fields, splits, remeshing, checks."""
    if not s:
        return "-"
    return "/".join("%.1f" % s.get(k, 0.0) for k in ("field", "split", "relax", "check"))


HEADER = "\t".join([
    "name", "size", "reference elements", "uniform", "field",
    "exact curvature", "smallest", "estimated curvature", "smallest", "thin walls", "smallest",
    "surface points (given->sized)", "sized surface refused", "outcome", "run s", "constrained tets", "elements", "size ratio bins",
    "slowest stages", "driving faces",
    "steiner points (top faces inside+border)", "worst quality by stage", "worst element",
    "total s", "sizing s (field/split/relax/check)",
])


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("cli")
    parser.add_argument("work")
    parser.add_argument("--seconds", type=float, default=120.0)
    parser.add_argument("--size-only", action="store_true")
    parser.add_argument("--surface", action="store_true")
    parser.add_argument("--cases")
    parser.add_argument("names", nargs="*")
    args = parser.parse_args()

    reference = os.environ.get("MITCAD_MESHER_REFERENCE", "")
    index_path = os.path.join(reference, "index.json")
    if not reference or not os.path.exists(index_path):
        print("mesher diagnosis: MITCAD_MESHER_REFERENCE names no folder with index.json")
        return 2
    with open(index_path, encoding="utf-8") as f:
        index = json.load(f)
    chosen = list(args.names)
    if args.cases:
        chosen += read_names(args.cases)
    cases = index["cases"]
    if chosen:
        by_name = {c["name"]: c for c in cases}
        missing = [n for n in chosen if n not in by_name]
        if missing:
            print("mesher diagnosis: the reference has no body " + ", ".join(missing))
            return 2
        cases = [by_name[n] for n in chosen]
    os.makedirs(args.work, exist_ok=True)
    limit = 0.0 if args.size_only else args.seconds
    tsv_path = os.path.join(args.work, "diagnosis.tsv")
    with open(tsv_path, "w", encoding="utf-8") as tsv:
        tsv.write(HEADER + "\n")
        print(HEADER, flush=True)
        for case in cases:
            name = case["name"]
            step = os.path.join(reference, case["step"])
            if sha256(step) != case["sha256"]:
                print("%s: %s is not the file the reference meshed" % (name, case["step"]), flush=True)
                continue
            with open(os.path.join(reference, case["result"]), encoding="utf-8") as f:
                stored = json.load(f)
            script = os.path.join(args.work, name + ".script.json")
            query = os.path.join(args.work, name + ".diagnose.query.json")
            answer_path = os.path.join(args.work, name + ".diagnosis.json")
            with open(script, "w", encoding="utf-8") as f:
                json.dump([{"cmd": "import_file", "path": step, "wrap": False}], f)
            q = {"query": "simulation_mesh_body", "mesh": {"max_size": case["max_size"]},
                 "diagnose": {"seconds": limit, "surface": args.surface}}
            if case.get("body"):
                q["body"] = case["body"]
            with open(query, "w", encoding="utf-8") as f:
                json.dump(q, f)
            if os.path.exists(answer_path):
                os.replace(answer_path, answer_path + ".old")
            started = time.monotonic()
            try:
                done = subprocess.run([args.cli, "run", script, "--query", query, answer_path],
                                      capture_output=True, text=True, timeout=limit + 900)
                status = done.returncode
                output = (done.stdout + done.stderr).strip().replace("\n", " ")
            except subprocess.TimeoutExpired:
                status, output = "timeout", "the command line did not answer in time"
            seconds = time.monotonic() - started
            if status != 0 or not os.path.exists(answer_path):
                line = "%s\tFAILED (%s): %s" % (name, status, output[:400])
            else:
                with open(answer_path, encoding="utf-8") as f:
                    answer = json.load(f)
                line = summary(name, case["max_size"], stored.get("elements"), answer, seconds)
            tsv.write(line + "\n")
            tsv.flush()
            print(line, flush=True)
    return 0


if __name__ == "__main__":
    sys.exit(main())
