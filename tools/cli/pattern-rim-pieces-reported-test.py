# SPDX-License-Identifier: MIT
"""The inner rim's chamfer of the reported nozzle on a domed tube, repeated
by a Circular Pattern and a Mirror (GitHub mitcad/Mitcad#1633, mitcad#4715;
never committed), built by the real kernel.

The design is the reporter's `dome089.mitcad` in `github-1633/` under
MITCAD_MITCAD_REPORTED, found by its content id or by the id of the report's
`dome089.zip` that holds it, copied into the work folder. Revolve1 (F2): a
tube closed by a dome, revolved a full turn about Z from Sketch1 on XZ, so
that its faces' seams lie at +X; its inner wall is F2:side(c1[c18,c7]), the
inner dome F2:side(c18[c1,c16]). A nozzle at +X (Extrude1, Extrude2: tube
and flange), its bore cut through into the tube (Extrude3, F9, the bore's
wall F9:side(c1)), bolt holes and their chamfers (CircularPattern1), the
flange's chamfers and roundings, and Chamfer4 (F23): 0.5 mm on the bore's
rim inside the tube, picked on the piece #1 of that rim on the inner wall
(the wall's seam cuts the rim there in two). CircularPattern2 (F24): the
nozzle's ten features with Chamfer4, Quantity 4 over 360 degrees about the
tube's axis. The report: Chamfer4 was not repeated on the three copies
("the copies lack its edges"), with Adjust, Identical and Optimized alike,
as each copy's rim is whole (no seam crosses it) and so has no piece #1.

The checks, each by mitcad-cli run on the design:

- as saved (Adjust): CircularPattern2 builds without a warning; the
  original's rim and each copy's rim chamfered (the chamfer's faces there,
  of the original's area within a relative 1e-3: a copy without the chamfer
  has none), no sharp edge left between the bore's wall (or its copy) and
  the inner wall or dome;
- Adjust, Identical and Optimized each in preview and on OK, the same;
- the nine features without Chamfer4, the report's first picture: the
  copies' rims sharp, the original's chamfered by Chamfer4 itself;
- a Mirror of the ten features about the YZ plane in place of the
  pattern: the image's rim (at -X, whole) chamfered as the original's.

Skipped when the folder or the design is not there.

  python3 pattern-rim-pieces-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import re
import sys

from reported_designs import check, feature, find_design, load, run

FOLDER = "github-1633"
DESIGN = "b7117837"  # dome089.mitcad
ARCHIVE = "d76ede8b"  # dome089.zip, the report's attachment
SKIP = "pattern rim pieces reported: skipped"

BODY = "F2.b0"
PATTERN = "F24"
CHAMFER = "F23"
BORE = "F9:side(c1)"
WALLS = ("F2:side(c1[c18,c7])", "F2:side(c18[c1,c16])")
COPIES = 4
TOLERANCE = 1e-3
FACES = {"query": "faces", "body": BODY}


def faces_of(name):
    """The two faces of an edge name `E{a|b}` or `E{a|b}#k` at the top level
    (the faces' own names hold `|`, `{` and `}` in their keys); None for
    another name."""
    if not isinstance(name, str) or not name.startswith("E{"):
        return None
    depth = 0
    parts = []
    start = 2
    for i in range(2, len(name)):
        c = name[i]
        if c in "([{":
            depth += 1
        elif c in ")]}":
            if depth == 0:
                parts.append(name[start:i])
                break
            depth -= 1
        elif c == "|" and depth == 0:
            parts.append(name[start:i])
            start = i + 1
    return parts if len(parts) == 2 else None


def piece_of(face, whole):
    """True when `face` is `whole` or a piece of it (`whole#k`)."""
    return face == whole or face.startswith(whole + "#")


def on_rim(edge, bore):
    """True when the edge name `edge` lies between the bore's wall `bore`
    and the inner wall or dome."""
    faces = faces_of(edge)
    if faces is None:
        return False
    a, b = faces
    return any(piece_of(x, bore) and any(piece_of(y, wall) for wall in WALLS)
               for x, y in ((a, b), (b, a)))


def chamfer_area(faces, prefix, bore):
    """The area of the faces named `<prefix>(<edge>)` (a piece `#k` of one
    too) on an edge between the bore's wall `bore` and the inner wall or
    dome."""
    area = 0.0
    for face in faces:
        for name in face.get("names", []):
            whole = re.sub(r"#\d+$", "", name)
            if (whole.startswith(prefix + "(") and whole.endswith(")")
                    and on_rim(whole[len(prefix) + 1:-1], bore)):
                area += float(face["area"])
                break
    return area


def copy_bore(uid, n):
    return f"{uid}:inst{n}({BORE})"


def rims(bore, key):
    """`expect` steps of the rim between the bore's wall `bore` and the
    inner wall and dome: `no_edge` (sharp edges gone; a name without `#k`
    finds every piece) or `has_edge`."""
    return [{"expect": {"body": BODY, key: f"E{{{wall}|{bore}}}"}} for wall in WALLS]


def pattern(stored, compute, features=None):
    """CircularPattern2's definition as stored, with `compute` and, when
    given, other features."""
    definition = {k: v for k, v in feature(stored, "CircularPattern2").items()
                  if k not in ("uid", "name", "component", "visible", "suppressed")}
    definition["quantity"] = COPIES
    definition["angle"] = 2.0 * math.pi
    definition["compute"] = compute
    if features is not None:
        definition["objects"] = {"type": "features", "features": features}
    return definition


def chamfered(cli, work, case, design, steps, uid, copies):
    """After `steps` (the pattern or mirror `uid` built without a warning):
    the original's rim and the copies' (elements 1 to `copies` - 1)
    chamfered alike, no sharp edge left there."""
    steps = steps + [
        {"expect": {"feature": CHAMFER, "status": "ok"}},
        {"expect": {"feature": uid, "status": "ok", "bodies": 1}},
        {"expect": {"query": {"query": "feature", "uid": uid},
                    "result": {"status": "ok", "level": None}}}]
    steps += rims(BORE, "no_edge")
    for n in range(1, copies):
        steps += rims(copy_bore(uid, n), "no_edge")
    _, faces = run(cli, work, case, design, steps, query=FACES)
    check(isinstance(faces, list), f"{case}: the faces query answered {faces}")
    original = chamfer_area(faces, f"{CHAMFER}:chamfer", BORE)
    check(original > 0.0, f"{case}: the original rim has no chamfer face")
    for n in range(1, copies):
        area = chamfer_area(faces, f"{uid}:chamfer", copy_bore(uid, n))
        check(abs(area - original) <= TOLERANCE * original,
              f"{case}: the chamfer on copy {n}'s rim has {area:.4f} mm2, "
              f"the original's {original:.4f} mm2")
    print(f"ok   {case}: the original's rim and {copies - 1} copies' chamfered "
          f"({original:.4f} mm2 each), no sharp rim left")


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
    uids = {f.get("name"): f.get("uid") for f in stored.get("features", [])}
    check(uids.get("Chamfer4") == CHAMFER and uids.get("CircularPattern2") == PATTERN,
          f"the design's features are {sorted(uids)}")
    features = feature(stored, "CircularPattern2")["objects"]["features"]
    check(CHAMFER in features and len(features) == 10,
          f"CircularPattern2 repeats {features}")
    check(feature(stored, "Chamfer4")["edges"] == [f"E{{{WALLS[0]}|{BORE}}}#1"],
          "Chamfer4 is not on the rim's piece #1")

    # As saved: the pattern with the default compute option (Adjust).
    chamfered(options.cli, work, "saved", design, [], PATTERN, COPIES)

    # Each compute option, in preview and on OK.
    for compute in ("adjust", "identical", "optimized"):
        edit = {"cmd": "edit_feature", "uid": PATTERN, "def": pattern(stored, compute)}
        chamfered(options.cli, work, compute, design, [{"preview": edit}, edit],
                  PATTERN, COPIES)

    # The nine features without Chamfer4 (the report's first picture): the
    # original's rim chamfered by Chamfer4 itself, the copies' sharp.
    nine = [f for f in features if f != CHAMFER]
    steps = [{"cmd": "edit_feature", "uid": PATTERN, "def": pattern(stored, "adjust", nine)},
             {"expect": {"feature": PATTERN, "status": "ok", "bodies": 1}}]
    steps += rims(BORE, "no_edge")
    for n in range(1, COPIES):
        steps += [{"expect": {"body": BODY, "has_edge": f"E{{{WALLS[0]}|{copy_bore(PATTERN, n)}}}"}}]
    run(options.cli, work, "nine", design, steps)
    print("ok   nine features: the original's rim chamfered, the copies' sharp")

    # A Mirror of the ten features about YZ in place of the pattern: the
    # image's rim at -X is whole, as the copies' are.
    mirror = {"type": "mirror", "objects": {"type": "features", "features": features},
              "plane": "yz", "compute": "adjust"}
    chamfered(options.cli, work, "mirror", design,
              [{"cmd": "delete_feature", "uid": PATTERN},
               {"cmd": "add_feature", "uid": "F25", "def": mirror}],
              "F25", 2)
    return 0


if __name__ == "__main__":
    sys.exit(main())
