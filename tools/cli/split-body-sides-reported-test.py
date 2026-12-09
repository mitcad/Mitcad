# SPDX-License-Identifier: MIT
"""Split Body's pieces keep their ids across large parameter edits on the
reporter's design of GitHub mitcad/Mitcad#1340 (mitcad#3846; never
committed), built by the real kernel.

The report's archive is in `github-1340/` under MITCAD_MITCAD_REPORTED,
found by its content id (or the design in it by its own), copied into the
work folder. The design is a hinged box with a snap lid: a 40 x box_l x 30
block (box_l = 50 mm) split by the xy plane (SplitBody1), the lower piece
(the block's body) and the upper one (SplitBody1's first own body) each
shelled open at the cut face (Shell2, Shell1), with hinge, lock and the
two pieces made components joined by AsBuiltJoint1. The reporter set
box_l to 20 mm and back to 50 mm: the pieces' volumes change 2.5 times,
more than matching by volume and centre allows, and the upper piece got a
new id, so Shell1 and every later feature on the upper piece failed ("is a
piece SplitBody1 no longer makes"). The design was saved so: SplitBody1
remembers the upper piece's first id as gone and its new one as made.

Now each piece alone on its side of the single plane continues the piece
that was there (mitcad#3846). mitcad-cli run opens the design:

- as saved: the reported failure stays as it was saved (opening does not
  bind Shell1 to the upper piece's newer id or the newer id to Shell1);
- box_l set to 20 mm, saved: the upper piece matches its first id again,
  which is older than the newer one, so it takes it back (the saved
  design's recovery); then 50 mm, saved; then reopened as saved, 20 mm and
  50 mm again, each saved and reopened.

After each step no feature fails; SplitBody1, Shell1, Shell2, Sketch2,
hinge, lock and AsBuiltJoint1 have no error, and no feature says a body is
a piece no longer made or another piece; SplitBody1 remembers two pieces
made, the block's body below the plane and its first own body above it, of
40 x box_l x 15 mm each, and the newer id as gone.

Skipped when the folder or the design is not there.

  python3 split-body-sides-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from reported_designs import check, feature, find_design, load, run  # noqa: E402

FOLDER = "github-1340"
IDS = ("0f4bd9e0", "0b213998")  # the archive, the design in it
SKIP = "split body sides reported: skipped"

SPLIT = "SplitBody1"
LOWER = "F2.b0"  # the block's body, below the plane
UPPER = "F3.b0"  # SplitBody1's first own body, above it
NEWER = "F3.b1"  # the id the upper piece got in the reported failure
NAMED = ("SplitBody1", "Shell1", "Shell2", "Sketch2", "hinge", "lock", "AsBuiltJoint1")
LOST = ("no longer makes", "is now another piece")
VOLUME = 1e-3  # relative


def timeline(cli, work, case, design, steps, save=None):
    _, answer = run(cli, work, case, design, steps, query={"query": "timeline"}, save=save)
    return answer["features"]


def said(entry):
    """What a timeline entry says: its error and its notices."""
    texts = [entry.get("error") or ""]
    texts += [n.get("text") or n.get("message") or str(n) for n in entry.get("notices", [])]
    return " ".join(texts)


def built(features, saved, length, case):
    """The design after `case` at box_l = `length`: no feature fails, the
    named ones have no error, none says a piece was lost, and SplitBody1
    remembers the two pieces on their sides."""
    by_name = {f["name"]: f for f in features}
    for name in NAMED:
        check(name in by_name, f"{case}: no feature {name}")
    failed = [f"{f['name']}: {said(f)}" for f in features if f["status"] == "error"]
    check(not failed, f"{case}: features fail: {failed}")
    lost = [f"{f['name']}: {said(f)}" for f in features if any(w in said(f) for w in LOST)]
    check(not lost, f"{case}: pieces lost: {lost}")
    split = feature(load(saved), SPLIT)
    groups = split.get("split_pieces") or []
    check(len(groups) == 1 and groups[0]["body"] == LOWER,
          f"{case}: {SPLIT} remembers {groups}")
    made = {p["body"]: p for p in groups[0]["pieces"] if not p.get("gone")}
    check(sorted(made) == sorted([LOWER, UPPER]),
          f"{case}: {SPLIT} made {sorted(made)}, not {LOWER} and {UPPER}")
    check(made[LOWER]["centre"][2] < 0 < made[UPPER]["centre"][2],
          f"{case}: {LOWER} at z {made[LOWER]['centre'][2]}, {UPPER} at "
          f"{made[UPPER]['centre'][2]}: not below and above the plane")
    volume = 40.0 * length * 15.0
    for body, piece in made.items():
        check(abs(piece["volume"] - volume) <= VOLUME * volume,
              f"{case}: {body}'s volume {piece['volume']}, not {volume}")
    gone = [p["body"] for p in groups[0]["pieces"] if p.get("gone")]
    check(gone in ([], [NEWER]), f"{case}: gone {gone}")
    print(f"ok   {case}: {LOWER} below and {UPPER} above the plane, every feature built")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli = options.cli
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=IDS)
    if design is None:
        return 0

    # As saved: the reported failure, as it was saved.
    stored = feature(load(design), SPLIT)["split_pieces"][0]["pieces"]
    check({p["body"]: bool(p.get("gone")) for p in stored}
          == {LOWER: False, UPPER: True, NEWER: False},
          f"the design as saved: {SPLIT} remembers {stored}")
    features = timeline(cli, work, "as-saved", design, [])
    shell = {f["name"]: f for f in features}["Shell1"]
    check(shell["status"] == "error" and "no longer makes" in said(shell),
          f"as saved: Shell1 is {shell['status']}: {said(shell)}")
    print("ok   as saved: Shell1 names the upper piece's first id, which is gone")

    def length(value):
        return [{"cmd": "set_parameter", "name": "box_l", "value": value}]

    at = design
    for case, value in (("to-20", 20.0), ("to-50", 50.0), ("reopened", None),
                        ("again-to-20", 20.0), ("again-to-50", 50.0)):
        saved = os.path.join(work, f"{case}.mitcad")
        steps = length(value) if value is not None else []
        features = timeline(cli, work, case, at, steps, save=saved)
        built(features, saved, value if value is not None else 50.0, case)
        at = saved
    return 0


if __name__ == "__main__":
    sys.exit(main())
