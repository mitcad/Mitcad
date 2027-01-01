# SPDX-License-Identifier: MIT
"""Extrude from an object with an offset up to an object, joined, on the
reported design of MitCad Cloud report #1927 (mitcad#4925; never
committed).

The design is the reporter's in `cloud-1927/` under MITCAD_MITCAD_REPORTED,
found by its content id or by the id of the report's archive that holds it,
copied into the work folder. Body1 is a revolved pipe fitting (Revolve1: a
standing tube whose outside is a cylinder of radius 25 on a filleted base)
with a flange (Extrude1: Sketch3's lobed ring about a point 36 mm up,
outside radius 25 and bore 20, from 36 mm off the sketch up to the tube's
side, joined). The report: a second Extrude of Sketch3's ring, Start:
Object on Extrude1's start face (the flange's face) with Offset -8 mm,
To Object the tube's side, Join, "breaks the model"; the preview's body
was drawn without the tube's outside (faces that could not be meshed).

The checks, each by mitcad-cli run on the design with the real kernel, for
the reported ring (radii 10 and 14, `r{c10}`) and the ring of radii 14 and
20 (`r{c9}`), each with Offset -8 (the report's), 0 and 8 mm:

- the panel's preview of the extrusion builds, and with OK Extrude2
  computes and Body1 stays one valid solid;
- the start lies on the flange's face moved by Offset along the sketch
  normal, as Start: Offset moves the profile: Body1's volume grows by the
  ring's area times 8 from Offset -8 to 0 and again from 0 to 8 (the ring
  lies in the flange's bore and outside the body before it);
- for the reported case (the ring `r{c10}`, Offset -8):
  - the saved design opened again computes the same body;
  - the 3D view's meshing (mitcad-cli mesh-compare: the final tier and the
    preview tier) gives every face of the saved body a triangulation;
  - its run made again with MITCAD_BOOLEAN_TRACE: no boolean loses its
    face merge (mitcad#5052: the merge, giving up a join of two
    faces of the tube's side that meet at its seam, left their seam's
    curves swapped, and the join was made again without the merge, losing
    all its face joins; port patch 5052 puts the curves back).

Every case runs, a failing one too: the checker's findings on Body1 as
saved and after each case are printed (kind, faces, edges, what), and the
test fails at the end with the failing cases. With MITCAD_BOOLEAN_TRACE
set, a failing case's run is made again and its boolean trace lines
printed; MITCAD_BOOLEAN_DUMP's folder (made when missing) then gets the
operands and results as BREP files.

Skipped when the folder or the design is not there.

  python3 extrude-object-start-offset-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import subprocess

from reported_designs import check, feature, find_design, load, run, timed_run

FOLDER = "cloud-1927"
DESIGN = "aef9e75c"  # 024.mitcad
ARCHIVE = "2446c33d"  # the report's archive that holds it
SKIP = "extrude object start offset reported: skipped"
BODY = "F2.b0"
NAME = "Extrude2"
# The rings of Sketch3 about the flange's centre: (region, inner, outer).
RINGS = [("r{c10}", 10.0, 14.0), ("r{c9}", 14.0, 20.0)]
OFFSETS = [-8.0, 0.0, 8.0]
BODIES = {"query": "bodies", "properties": True}
# The reported case, also opened again and meshed; its booleans must keep their
# face merge (mitcad#5052).
REPORTED = ("r{c10}", -8.0)
# The boolean trace's words where the merge broke a result, which then keeps
# the faces as the operation made them (boolean.cpp, run_operation).
REMAKE = "the merge broke the result"
CHECK = {"query": "check_geometry", "bodies": [BODY], "intersections": False}


def extrusion(stored, region, offset):
    """The reported Extrude of `region`: from Extrude1's start face moved
    by `offset`, up to Extrude1's object (the tube's side), joined to
    Body1."""
    flange = feature(stored, "Extrude1")
    profile = flange["profiles"][0]
    start = {"type": "face", "body": BODY, "face": f"{flange['uid']}:start({profile['region']})"}
    return {"type": "extrude",
            "profiles": [{"sketch": profile["sketch"], "region": region}],
            "start": {"type": "object", "object": start, "offset": offset},
            "extent": {"type": "to_object", "object": flange["extent"]["object"]},
            "operation": "join", "participants": [BODY]}


def one_body(case, answer):
    """The volume of Body1, the only body, a solid."""
    bodies = answer.get("bodies", answer) if isinstance(answer, dict) else answer
    check(isinstance(bodies, list) and len(bodies) == 1,
          f"{case}: {len(bodies) if isinstance(bodies, list) else bodies} bodies, not one")
    body = bodies[0]
    check(body.get("uid") == BODY, f"{case}: the body is {body.get('uid')}, not {BODY}")
    check(body.get("kind") == "solid", f"{case}: the body is {body.get('kind')}, not a solid")
    return float(body["volume"])


def verdict(case, answer):
    """Whether the checker found Body1 valid (check_geometry's answer),
    with its findings printed."""
    body = answer["bodies"][0]
    valid = bool(body.get("valid"))
    print(f"{'ok  ' if valid else 'note'} {case}: Body1 {'valid' if valid else 'not valid'}, "
          f"{body.get('faces')} faces, findings {body.get('counts')}")
    for finding in answer.get("findings", []):
        print(f"  {finding.get('severity')} {finding.get('kind')}: faces {finding.get('faces')} "
              f"edges {finding.get('edges')} detail {finding.get('detail')} value {finding.get('value')} "
              f"part {finding.get('part')} at {finding.get('at')}")
    return valid


def traced(cli, work, case, design):
    """With MITCAD_BOOLEAN_TRACE set: the case's script run again, its
    boolean trace lines printed."""
    if not os.environ.get("MITCAD_BOOLEAN_TRACE"):
        return
    dump = os.environ.get("MITCAD_BOOLEAN_DUMP")
    if dump:
        os.makedirs(dump, exist_ok=True)
    script = os.path.join(work, f"{case}-script.json")
    done = timed_run(case + "-traced", [cli, "run", script, "--open", design])
    lines = [line for line in done.stderr.splitlines() if "trace" in line or "rror" in line]
    for line in lines[:80]:
        print(f"  {line}")
    if len(lines) > 80:
        print(f"  ... {len(lines) - 80} more lines")


def merge_kept(cli, work, case, design):
    """The case's script run again with MITCAD_BOOLEAN_TRACE: no boolean of
    it (Extrude1's join and the case's, the preview's and OK's) is made
    again without its face merge (REMAKE in its trace line, mitcad#5052)."""
    script = os.path.join(work, f"{case}-script.json")
    done = timed_run(case + "-merge", [cli, "run", script, "--open", design],
                     env=dict(os.environ, MITCAD_BOOLEAN_TRACE="1"))
    check(done.returncode == 0, f"{case}: the traced run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    lines = [line.strip() for line in done.stderr.splitlines() if line.startswith("boolean-trace:")]
    check(lines, f"{case}: the traced run wrote no boolean trace lines")
    remade = [line for line in lines if REMAKE in line]
    for line in remade:
        print(f"  {line[:300]}")
    check(not remade, f"{case}: {len(remade)} of {len(lines)} booleans lost their face merge")
    print(f"ok   {case}: {len(lines)} booleans, each with its face merge kept")


def meshed(cli, work, case, design):
    """mesh-compare of `design`: every face triangulated by the view's
    final tier (a) and its preview tier (b)."""
    report = os.path.join(work, f"{case}-meshes.json")
    done = subprocess.run([cli, "mesh-compare", design, "--report", report], capture_output=True, text=True,
                          encoding="utf-8", errors="replace")
    check(done.returncode == 0, f"{case}: mesh-compare failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    answer = load(report)
    check(answer.get("status") == "ok", f"{case}: mesh-compare's status is {answer.get('status')}")
    columns = answer["columns"]
    missing = []
    for row in answer["faces"]:
        face = dict(zip(columns, row))
        for tier in ("a", "b"):
            if not face[f"triangulated_{tier}"]:
                missing.append(f"face {face['face']} ({face['surface']}, {face['area']:.3f} mm2) "
                               f"in the {'final' if tier == 'a' else 'preview'} tier")
    for tier in ("a", "b"):
        check(answer[tier]["failed"] == 0, f"{case}: {answer[tier]['failed']} faces failed in tier {tier}")
    check(not missing, f"{case}: faces without a triangulation: {'; '.join(missing)}")
    print(f"ok   {case}: {len(answer['faces'])} faces meshed in both tiers")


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
    names = [f.get("name") for f in stored.get("features", [])]
    check(names == ["Sketch1", "Revolve1", "Plane1", "Sketch2", "Sketch3", "Extrude1"],
          f"the design's features are {names}")

    _, (answer, checked) = run(options.cli, work, "as-saved", design,
                               [{"expect": {"feature": "Extrude1", "status": "ok", "bodies": 1}}],
                               query=[BODIES, CHECK])
    before = one_body("as saved", answer)
    print(f"ok   Body1 as saved: {before:.3f} mm3")
    verdict("as saved", checked)

    failed = []
    for region, inner, outer in RINGS:
        area = math.pi * (outer * outer - inner * inner)
        volumes = {}
        for offset in OFFSETS:
            case = f"{region[2:-1]}-offset{offset:+.0f}"
            command = {"cmd": "add_feature", "name": NAME, "def": extrusion(stored, region, offset)}
            reported = (region, offset) == REPORTED
            saved = os.path.join(work, f"{case}.mitcad") if reported else None
            # A script's preview step requires the preview's status to be ok.
            steps = [{"preview": command}, command,
                     {"expect": {"feature": NAME, "status": "ok"}},
                     {"expect": {"bodies": 1}}]
            try:
                _, (answer, checked) = run(options.cli, work, case, design, steps, query=[BODIES, CHECK],
                                           save=saved)
                volumes[offset] = one_body(case, answer)
                check(volumes[offset] > before, f"{case}: Body1 has {volumes[offset]} mm3, not more than {before}")
                valid = verdict(case, checked)
                print(f"ok   {case}: Body1 {volumes[offset]:.3f} mm3")
                if reported:
                    # Opened again: the same.
                    _, again = run(options.cli, work, case + "-reopened", saved,
                                   [{"expect": {"feature": NAME, "status": "ok", "bodies": 1}}], query=BODIES)
                    reopened = one_body(case + " reopened", again)
                    check(abs(reopened - volumes[offset]) <= 1e-6 * volumes[offset],
                          f"{case}: {reopened} mm3 opened again, {volumes[offset]} as built")
                    print(f"ok   {case}: the same opened again")
                    meshed(options.cli, work, case, saved)
                check(valid, f"{case}: Body1 is not a valid solid after the join")
                if reported:
                    merge_kept(options.cli, work, case, design)
            except SystemExit:
                failed.append(case)
                traced(options.cli, work, case, design)
        if len(volumes) < len(OFFSETS):
            continue
        moved = True
        for low, high in ((-8.0, 0.0), (0.0, 8.0)):
            grown = volumes[high] - volumes[low]
            if abs(grown - (high - low) * area) > 1e-3 * (high - low) * area:
                print(f"FAIL: {region}: from Offset {low:+.0f} to {high:+.0f} Body1 grows by {grown:.4f} mm3, "
                      f"not the ring's area times {high - low:.0f} ({(high - low) * area:.4f})")
                failed.append(f"{region} {low:+.0f}..{high:+.0f}")
                moved = False
        if moved:
            print(f"ok   {region}: each 8 mm of Offset moves the start along the sketch normal")
    check(not failed, f"failing cases: {', '.join(failed)}")
    print("extrude object start offset reported: ok")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
