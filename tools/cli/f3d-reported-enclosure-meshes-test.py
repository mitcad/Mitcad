# SPDX-License-Identifier: MIT
"""A reporter's enclosure and its backplate, each with inserted meshes,
import with their meshes placed and the final solids of the file
(GitHub mitcad/Mitcad#930, mitcad#2899; never committed).

The designs are the reporter's files under MITCAD_MITCAD_REPORTED
(`github-930`), found by their content ids (the first 8 hex digits of the
SHA-256 of the `.f3d` or of the `.zip` that holds it) and copied into the
work folder: the full enclosure (56 timeline items) and the backplate
(18 items).

What mitcad#2899 fixed, checked on both (the outcomes of the bundle
check of 14.12.2026):

- The import finishes and is not stopped; the enclosure has 56 timeline
  items, the backplate 18.
- Every Base Mesh Feature row brings its mesh in, parametric: newer mesh
  body records have a prologue four bytes longer, and the two stored
  placements were read early and refused ("the mesh body's two
  placements differ"); the mesh body's earlier container (before its
  face-grouping step) was reported as placed by no mesh body. No note or
  warning says either.
- The backplate's undecoded Modify row is a rigid move of its second mesh,
  replayed as a Move of the mesh body, parametric.
- Every other item is parametric (the Convert Mesh rows as MitCad's
  Convert Mesh, verified against the history; the enclosure's Extrude6,
  Extrude19 and Sketch15, which the report of GitHub #930 named, too),
  except the face-grouping rows, skipped with their note (a mesh body
  brought in keeps no face groups).
- Every body stored in the file is matched by a replayed one of the same
  volume (relative difference at most 1e-3): the replay, or the
  stored-geometry safeguard where a step cannot be replayed faithfully.

The enclosure's two rectangular patterns are symmetric in both directions
(mitcad#4975): the file puts an even count's extra copy ahead of the
original, and numbers the suppressed elements alternately ahead and behind
it. R-Pattern2 (12 x 11, 95 elements suppressed) is parametric with the
file's 37 copies (before: 9658 mm3 removed against the file's 11432 mm3).

R-Pattern1 (3 x 4, nothing suppressed, optimized compute) is parametric
(mitcad#5012): its feature's tool is two slots, and the four copies of the
second slot that would run over the inner edge of a wall leave a floor of
the tool on the wall where the original slot leaves none; the optimized
compute leaves them out, so the pattern removes nine times its
extrusion's volume, eleven copies less those four slots, as the file
does. Before, MitCad cut them and the item fell back to the stored
geometry. Each item that is not parametric must say why in its note (an
accurate report); their outcomes and notes are printed.

The backplate's first converted body has the file's faces (mitcad#5072;
before: 213 against 100). Its mesh has four rounded corners and four
slots with round ends whose chords lie 0.031 and 0.028 mm off the rounds;
Convert Mesh makes such a run of chords one arc within its tolerance
(mitcad#5013), and the import tries the conversion within 0.05 mm first.
Its side drawn as two lines whose ends the file keeps at one place, without
a constraint joining them, stays one face: the sketch import holds such
ends together where a solve parts them (`sketch/touches.rs`). Every item of
both designs stays as listed above: the enclosure's Extrude6, started on a
wall of that body, kept its start face and the wall 3.9e-7 mm apart inside
the joined body until the join within the import's tolerance took such
faces in (mitcad#5072); where it is not parametric, the faces of its own
result are printed. The second converted body is the
faceted mode's, whose curved regions stay planar facets (62 faces against
23); its face counts are printed, not checked.

Skipped when the folder or a design is not there.

  python3 f3d-reported-enclosure-meshes-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import math
import os
import subprocess
import sys
import zipfile

FOLDER = "github-930"
# Per design: the `.f3d`'s content id and the reporter's archive's.
DESIGNS = {
    "enclosure": {"26cc9779", "4b6978bb"},
    "backplate": {"d496c08b", "e45e331a"},
}
SKIP = "f3d reported enclosure meshes: skipped"
VOLUME_TOLERANCE = 1e-3
MESH_ROW = "Base Mesh Feature"
MESH_NOTES = ("two placements differ", "no mesh body of the design places it")
# The enclosure's items mitcad#2899 names, printed with their outcomes.
NAMED = ("Extrude6", "R-Pattern1", "R-Pattern2", "Sketch15", "Extrude19")
# Per design: its number of timeline items, and the items that may come in
# otherwise than parametric with the outcomes they may have; every other
# item must be parametric.
EXPECTED = {
    "enclosure": (56, {
        "GenerateFaceGroups1": ("skipped",),
    }),
    "backplate": (18, {
        "GenerateFaceGroups1": ("skipped",),
        "GenerateFaceGroups2": ("skipped",),
    }),
}
# Per design: the replayed bodies (by their uid) that must have as many
# faces as the file's body matched to them (mitcad#5072: the backplate's
# body from its first Convert Mesh, the analytic one).
SAME_FACES = {"backplate": ("F1.b0",)}
# The enclosure's item whose join kept its start face on a wall inside the
# body with the mesh converted within 0.05 mm (mitcad#5072): where it is not parametric, the
# faces of its own result are printed (print_kept_result).
SLIT_ITEM = "Extrude6"
# The enclosure's item whose cut left a skin of 1e-6 mm (W-168): where it is
# not parametric, the walls its import's cuts kept are printed (print_thin_walls).
SKIN_ITEM = "Extrude19"


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_designs(work):
    """{label: path} of the designs copied into `work`, or None after the
    skip line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    found = {}
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        lower = name.lower()
        if not os.path.isfile(path) or not lower.endswith((".f3d", ".zip")):
            continue
        with open(path, "rb") as f:
            data = f.read()
        own = content_id(data)
        candidates = []
        if lower.endswith(".f3d"):
            candidates.append((own, data))
        else:
            with zipfile.ZipFile(path) as z:
                for info in z.infolist():
                    if info.filename.lower().endswith(".f3d"):
                        inner = z.read(info)
                        candidates.append((own, inner))
                        candidates.append((content_id(inner), inner))
        for label, ids in DESIGNS.items():
            if label in found:
                continue
            for cid, content in candidates:
                if cid in ids:
                    design = os.path.join(work, f"{label}.f3d")
                    with open(design, "wb") as f:
                        f.write(content)
                    found[label] = design
                    break
    missing = sorted(set(DESIGNS) - set(found))
    if missing:
        print(f"{SKIP} (no {', '.join(missing)} design under {folder})")
        return None
    return found


def run(command, env=None):
    done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8",
                          errors="replace", env=env)
    return done.returncode, done.stdout or "", done.stderr or ""


def check_design(cli, work, label, design, failures):
    imported = os.path.join(work, f"{label}.mitcad")
    report_path = os.path.join(work, f"{label}-report.json")
    status, out, err = run([cli, "import-f3d", design, "--save", imported,
                            "--report", report_path, "--hang-limit", "1200"])
    with open(os.path.join(work, f"{label}-output.txt"), "w", encoding="utf-8") as f:
        f.write(out + err)
    if status != 0:
        failures.append(f"{label}: the import failed ({status}):\n{(out + err)[-4000:]}")
        return
    with open(report_path, encoding="utf-8") as f:
        designs = json.load(f)["designs"]
    for report in designs:
        if report.get("stopped"):
            failures.append(f"{label}: the import stopped: {json.dumps(report.get('stopped'))}")
        items = report.get("items", [])
        outcomes = {}
        for item in items:
            outcomes[item.get("outcome")] = outcomes.get(item.get("outcome"), 0) + 1
        print(f"note {label}: {len(items)} items: {json.dumps(outcomes, sort_keys=True)}")

        mesh_rows = 0
        modify_rows = 0
        for item in items:
            name = str(item.get("name"))
            kind = str(item.get("type"))
            outcome = item.get("outcome")
            note = str(item.get("note") or "")
            if outcome != "parametric" or name in NAMED:
                print(f"note {label}: {name} ({kind}) {outcome}: {note[:400]}")
            if outcome != "parametric" and not note:
                failures.append(f"{label}: {name} ({kind}) is {outcome} without a note")
            if any(text in note for text in MESH_NOTES):
                failures.append(f"{label}: {name}'s note: {note[:400]}")
            if name.startswith(MESH_ROW):
                mesh_rows += 1
                if outcome == "skipped":
                    failures.append(f"{label}: {name} is skipped: {note[:400]}")
            if label == "backplate" and ("Modify" in kind or name.startswith("Modify")):
                modify_rows += 1
                if outcome in ("skipped", "fallback"):
                    failures.append(f"{label}: the mesh move {name} is {outcome}: {note[:400]}")
            allowed = EXPECTED[label][1].get(name, ("parametric",))
            if outcome not in allowed:
                failures.append(f"{label}: {name} ({kind}) is {outcome}, not "
                                f"{' or '.join(allowed)}: {note[:400]}")
        if len(items) != EXPECTED[label][0]:
            failures.append(f"{label}: {len(items)} items, not {EXPECTED[label][0]}")
        if mesh_rows == 0:
            failures.append(f"{label}: no {MESH_ROW} row in the report")
        if label == "backplate" and modify_rows == 0:
            failures.append(f"{label}: no Modify row in the report")
        for warning in report.get("warnings", []):
            if any(text in str(warning) for text in MESH_NOTES):
                failures.append(f"{label}: warning: {str(warning)[:400]}")

        bodies = report.get("bodies", [])
        if not bodies:
            failures.append(f"{label}: no body of the file compared")
        checked = set()
        for body in bodies:
            print(f"note {label}: body {body.get('file')} -> {body.get('mitcad')}: volume "
                  f"{body.get('file_volume')} / {body.get('mitcad_volume')}, deviation "
                  f"{body.get('max_deviation')} mm, centres {body.get('center_distance')} mm, "
                  f"faces {body.get('file_faces')} / {body.get('mitcad_faces')}")
            uid = str(body.get("mitcad") or "").split(" ")[0]
            if uid in SAME_FACES.get(label, ()):
                checked.add(uid)
                if body.get("mitcad_faces") != body.get("file_faces"):
                    failures.append(f"{label}: the body {uid} has {body.get('mitcad_faces')} "
                                    f"faces against the file's {body.get('file_faces')}")
            difference = body.get("volume_difference")
            if body.get("mitcad") is None or difference is None:
                failures.append(f"{label}: the file's body {body.get('file')} has no replayed body")
            elif abs(difference) > VOLUME_TOLERANCE:
                failures.append(f"{label}: the file's body {body.get('file')}: volume "
                                f"{body.get('mitcad_volume')} against the file's "
                                f"{body.get('file_volume')} ({difference:+.2e})")
        for uid in SAME_FACES.get(label, ()):
            if uid not in checked:
                failures.append(f"{label}: no body of the file matched to {uid}")


def body_faces(cli, work, doc, position, name):
    """The faces of the body F1.b0 of `doc` with the marker at `position`."""
    script = os.path.join(work, f"{name}-script.json")
    request = os.path.join(work, f"{name}-query.json")
    answer = os.path.join(work, f"{name}.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"cmd": "set_marker", "position": position}], f)
    with open(request, "w", encoding="utf-8") as f:
        json.dump({"query": "faces", "body": "F1.b0", "geometry": True}, f)
    status, out, err = run([cli, "run", script, "--open", doc, "--query", request, answer])
    if status != 0 or not os.path.isfile(answer):
        print(f"note slit: the faces at {position} not listed ({status}): {(out + err)[-400:]}")
        return []
    with open(answer, encoding="utf-8") as f:
        faces = json.load(f)
    if isinstance(faces, dict):
        faces = faces.get("faces", [])
    return faces or []


def face_line(face):
    def fmt(values):
        return "[" + ",".join(f"{x:.5f}" for x in values) + "]" if values else "-"
    box = face.get("bbox") or {}
    names = face.get("names") or [face.get("name", "?")]
    return (f"{str(face.get('surface')):8s} A={float(face.get('area') or 0):10.4f} "
            f"o={fmt(face.get('origin') or face.get('center'))} "
            f"n={fmt(face.get('normal') or face.get('axis'))} "
            f"box={fmt(box.get('min'))}..{fmt(box.get('max'))} {str(names[0])[:40]}")


def print_kept_result(cli, work, design, item_name):
    """(mitcad#5072) Where the item is not parametric: the import again with
    its own result kept (--accept-deviations), its deviation, the faces it
    adds to the body and the pairs of planar faces of its result that face
    each other within 1e-3 mm (a slit the join left), printed, and the
    joins' traces of the slit check (MITCAD_BOOLEAN_TRACE): which test a
    pair of facing planes failed, or why a fuzzy join was not taken."""
    report_path = os.path.join(work, "enclosure-report.json")
    with open(report_path, encoding="utf-8") as f:
        items = json.load(f)["designs"][0].get("items", [])
    index = next((item.get("index") for item in items if item.get("name") == item_name), None)
    if not isinstance(index, int) or index < 1:
        print(f"note slit: {item_name} has no timeline index")
        return
    kept = os.path.join(work, "enclosure-kept.mitcad")
    env = dict(os.environ, MITCAD_BOOLEAN_TRACE="1")
    status, out, err = run([cli, "import-f3d", design, "--accept-deviations", str(index),
                            "--save", kept, "--hang-limit", "1200"], env)
    joins = 0
    slit_rows = []
    for row in (out + err).splitlines():
        if row.startswith("boolean-trace: whole-join"):
            joins += 1
            if "slit" in row:
                notes = row.split(" slit")[1:]
                slit_rows.append(f"join {joins}: slit" + " | slit".join(notes)[:600])
        elif item_name in row or "deviating result" in row:
            print(f"note slit: {row.strip()[:400]}")
    print(f"note slit: {joins} joins traced, {len(slit_rows)} with slit notes")
    for row in slit_rows[:12]:
        print(f"note slit: {row}")
    if status != 0 or not os.path.isfile(kept):
        print(f"note slit: the import with {item_name} kept failed ({status})")
        return
    before = body_faces(cli, work, kept, index - 1, "slit-before")
    after = body_faces(cli, work, kept, index, "slit-after")
    print(f"note slit: {item_name} kept: {len(before)} faces before, {len(after)} after")
    old = {face_line(face) for face in before}
    for face in after:
        if face_line(face) not in old:
            print(f"note slit:   new {face_line(face)}")
    for i, a in enumerate(after):
        for b in after[i + 1:]:
            if a.get("surface") != "plane" or b.get("surface") != "plane":
                continue
            n, m = a.get("normal") or [0, 0, 0], b.get("normal") or [0, 0, 0]
            if sum(p * q for p, q in zip(n, m)) > -0.999999:
                continue
            o, p = a.get("origin") or [0, 0, 0], b.get("origin") or [0, 0, 0]
            gap = abs(sum((x - y) * z for x, y, z in zip(o, p, n)))
            box_a, box_b = a.get("bbox") or {}, b.get("bbox") or {}
            meet = bool(box_a and box_b) and all(
                box_a["min"][k] <= box_b["max"][k] + 1e-3 and box_b["min"][k] <= box_a["max"][k] + 1e-3
                for k in range(3))
            if gap < 1e-3 and meet:
                cross = (n[1] * m[2] - n[2] * m[1], n[2] * m[0] - n[0] * m[2],
                         n[0] * m[1] - n[1] * m[0])
                sine = math.sqrt(sum(c * c for c in cross))
                print(f"note slit:   facing {gap:.3e} apart, angle {sine:.3e} "
                      f"(normals {n!r} {m!r}):\n"
                      f"note slit:     {face_line(a)}\nnote slit:     {face_line(b)}")


def print_thin_walls(cli, work, design):
    """(W-168) The import again with MITCAD_BOOLEAN_TRACE: the traces of the
    cuts that kept a wall below 1e-4 mm, with its thickness, or that were
    made again for a face bounding no material."""
    env = dict(os.environ, MITCAD_BOOLEAN_TRACE="1")
    status, out, err = run([cli, "import-f3d", design, "--save", os.path.join(work, "enclosure-traced.mitcad"),
                            "--hang-limit", "1200"], env)
    rows = [row for row in (out + err).splitlines()
            if row.startswith("boolean-trace:") and ("thinnest wall" in row or "bounding no material" in row)]
    print(f"note skin: the traced import ended with {status}, {len(rows)} cuts with a thin wall")
    for row in rows[:20]:
        print(f"note skin: {row[:900]}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    designs = find_designs(work)
    if designs is None:
        return 0
    failures = []
    for label in sorted(designs):
        check_design(options.cli, work, label, designs[label], failures)
    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        if any(SLIT_ITEM in failure for failure in failures) and "enclosure" in designs:
            print_kept_result(options.cli, work, designs["enclosure"], SLIT_ITEM)
        if any(SKIN_ITEM in failure for failure in failures) and "enclosure" in designs:
            print_thin_walls(options.cli, work, designs["enclosure"])
        return 1
    print("ok   the reported enclosure and backplate import with their meshes placed and "
          "the file's final solids")
    return 0


if __name__ == "__main__":
    sys.exit(main())
