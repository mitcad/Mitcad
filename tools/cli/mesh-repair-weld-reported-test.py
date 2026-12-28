# SPDX-License-Identifier: MIT
"""Repair Mesh, then Convert Mesh's Faceted solid at the same weld, on the
reporter's design of MitCad Cloud report #2313 (mitcad#5980; never
committed), with the real kernel.

The design is the reporter's `design.mitcad` in `cloud-2313/` under
MITCAD_MITCAD_REPORTED, found by its content id or by the id of the report's
archive that holds it, copied into the work folder. It holds an imported
mesh body twice: Base1 (F1) repaired by Repair1 (F2, weld 0.01 mm, holes up
to 10 mm) and that again by Repair2 (F3, 0.1 mm, 10 mm), in the root; and
Base2 (F7) moved by Move1 and repaired by Repair3 (F9, 0.01 mm, 10 mm) in
the active component. The report: Convert Mesh of Repair3's body at 0.01 mm
was refused as open and not manifold (edges of more than two triangles),
although Repair Mesh had made every edge manifold at that weld.

Each repair's body is read and converted (Faceted solid, its repair's weld,
0.5 degrees) with the timeline marker right after the repair: the design
removes Repair1's and Repair2's bodies later (RemoveBody1, RemoveBody2).

- the conversion never finds an edge of more than two triangles: a Repair
  Mesh result stays manifold when welded again at its own tolerance;
- the imported mesh is closed as it is (seven closed pieces, every edge on
  two triangles), with walls thinner than the weld. Each repair keeps it
  closed (mitcad#6190: before, the weld pressed those walls together, which
  tore 61 holes into the mesh, ten of them larger than Largest Hole, and
  pinched twelve pieces of four triangles off it, six without volume, so
  that no Largest Hole made it a solid): it says no hole filled or left, no
  edge of one triangle and no flat piece removed, and its body is closed;
- Repair1's and Repair3's bodies convert, and so does Repair3's with the
  Largest Hole of 35.565 mm that filled every hole before: to a solid of the
  volume of the seven pieces, within the weld on their area (the bound of
  the conversion's own check). The mesh holds needles 0.00001 mm wide turned
  over against the wall around them, which the geometry kernel cannot hold
  as faces: the sliver step takes them out (mitcad#6190). Repair2's (0.1 mm)
  converts or is refused for a later step than the weld.

Repair1's and Repair3's cases are asked in one run of the design, each
conversion undone before the next. Each repair's information is printed, so
the check's log records it.
Skipped when the folder or the design is not there.

  python3 mesh-repair-weld-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import re
import sys

from reported_designs import check, fail, feature, find_design, load, run, timed_run

FOLDER = "cloud-2313"
DESIGN = "ac8ccec7"  # design.mitcad
ARCHIVE = "2bfbe71d"  # the report's archive
SKIP = "mesh repair weld reported: skipped"
ANGLE = "0.5 deg"
# What a repair of the closed mesh never says: a hole, an open edge, a piece
# or a triangle taken out of the surface.
TORN = re.compile(r"\bholes?\b|Edges of one triangle|flat piece|standing alone|"
                  r"shared by more than two|onto its other side|lying on another")
# The Largest Hole that filled every hole of Repair3 before (mitcad#6190).
WIDER = "35.565 mm"
# The seven pieces welded at 0.01 mm, measured from the design's own
# triangles: their volume (mm3) and area (mm2).
VOLUME = 97249.848
AREA = 59671.373

# (case, the repair's name and uid, the component to convert in, the weld in
# mm); its body is the uid's first.
REPAIRS = [
    ("repair1", "Repair1", "F2", "C0", 0.01),
    ("repair2", "Repair2", "F3", "C0", 0.1),
    ("repair3", "Repair3", "F9", "C2", 0.01),
]


def conversion(uid, component, weld):
    """Convert Mesh (Faceted solid) of the repair `uid`'s body."""
    return {"cmd": "add_feature", "component": component,
            "def": {"type": "mesh_convert", "body": f"{uid}.b0", "tolerance": f"{weld} mm",
                    "mode": "faceted", "angle": ANGLE}}


def told_by(uid):
    """The steps that ask the repair `uid` and its body's mesh."""
    return [{"expect": {"feature": uid, "status": "ok"}},
            {"query": {"query": "feature", "uid": uid}},
            {"query": {"query": "mesh_stats", "body": f"{uid}.b0"}}]


def kept_closed(case, told, stats):
    """The repair left the closed mesh closed: its information (`told`, the
    feature's answer) says nothing torn, its body's edges are all on two
    triangles (`stats`)."""
    lines = told.get("infos") or []
    print(f"{case}: the repair says: {lines}; its mesh: {stats}")
    torn = [line for line in lines if TORN.search(line)]
    check(not torn, f"{case}: the repair tore the closed mesh: {torn}")
    check(stats["closed"] is True and stats["holes"] == 0,
          f"{case}: the repaired mesh is not closed: {stats}")


def one_solid(case, bodies, weld):
    """Convert Mesh of the repair's body made one solid body of the seven
    pieces' volume (`bodies`: the list the `bodies` query answers)."""
    solids = [b for b in bodies if b.get("kind") == "solid"]
    check(len(solids) == 1, f"{case}: wanted one solid body, got {len(solids)}")
    volume = solids[0]["volume"]
    check(abs(volume - VOLUME) <= weld * AREA,
          f"{case}: the solid holds {volume} mm3, the mesh {VOLUME} mm3")
    print(f"ok   {case}: a solid of {volume:.3f} mm3 (the mesh's {VOLUME} mm3)")


def converted(cli, work, design, cases):
    """The cases (case, the steps that lead to it, the repair's uid, the
    component, the weld) in turn in one run of the design: each repair asked,
    then its body converted, the bodies asked and the conversion undone. A
    script that fails writes no answers, so the repairs are then asked in a
    run of their own, for the log."""
    steps, asked = [], []
    for case, before, uid, component, weld in cases:
        steps += before + told_by(uid)
        asked.append((case, len(steps) - 2, weld))
        steps += [conversion(uid, component, weld),
                  {"query": {"query": "bodies", "properties": True}}, {"cmd": "undo"}]
    try:
        _, _, answers = run(cli, work, "solids", design, steps, answers=True)
    except SystemExit:
        repairs = [step for _, before, uid, _, _ in cases for step in before + told_by(uid)]
        _, _, answers = run(cli, work, "repairs", design, repairs, answers=True)
        print(f"the repairs before the failed conversion: {[a for a in answers if a is not None]}")
        raise
    for case, at, _ in asked:
        kept_closed(case, answers[at], answers[at + 1])
    for case, at, weld in asked:
        one_solid(case, answers[at + 3], weld)


def refusal(cli, work, case, design, steps, uid, component, weld):
    """Convert Mesh of the repair's body after `steps`: None when it
    converted, else the refusal's text (the feature's name before it taken
    off)."""
    script = os.path.join(work, f"{case}-convert-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps + [conversion(uid, component, weld)], f, indent=1)
    done = timed_run(f"{case}-convert", [cli, "run", script, "--open", design])
    if done.returncode == 0:
        return None
    output = (done.stdout or "") + (done.stderr or "")
    for line in output.splitlines():
        m = re.search(r"steps\[(\d+)\]: (.*)$", line)
        if m:
            check(m.group(1) == str(len(steps)),
                  f"{case}: a step before the conversion failed: {line}")
            return re.sub(r"^\S+?: ", "", m.group(2), count=1)
    tail = " | ".join(output.strip().splitlines()[-5:])[:1200]
    fail(f"{case}: mitcad-cli run failed ({done.returncode}) without a step's error: {tail}")
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    stored = load(design)
    names = [f["name"] for f in stored["features"]]
    for _, name, uid, _, _ in REPAIRS:
        check(feature(stored, name)["uid"] == uid, f"{name} is not {uid}")
    max_hole = feature(stored, "Repair3")["max_hole"]

    def after(name):
        return [{"cmd": "set_marker", "position": names.index(name) + 1}]

    # Repair1, Repair3, and Repair3 with the Largest Hole that filled every
    # hole before.
    cases = [(case, after(name), uid, component, weld)
             for case, name, uid, component, weld in REPAIRS if case != "repair2"]
    cases.append(("repair3-wider", [{"cmd": "set_parameter", "name": max_hole, "expression": WIDER}],
                  *cases[-1][2:]))
    converted(options.cli, work, design, cases)

    # Repair2 in runs of its own: its conversion may be refused.
    case, name, uid, component, weld = REPAIRS[1]
    _, _, answers = run(options.cli, work, f"{case}-repaired", design, after(name) + told_by(uid), answers=True)
    kept_closed(case, answers[-2], answers[-1])
    text = refusal(options.cli, work, case, design, after(name), uid, component, weld)
    check(text is None or not re.search(r"is open|more than two triangles|no volume", text),
          f"{case}: refused at the weld after the repair: {text}")
    print(f"ok   {case}: {'converted' if text is None else 'refused: ' + text}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
