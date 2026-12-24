# SPDX-License-Identifier: MIT
"""A reported vise of three components imports parametric with no
stored-body step, and its parameter changes rebuild as far as they do
(mitcad#3358, mitcad#3554; never committed).

The design is found by its content id (the first 8 hex digits of its
SHA-256) under MITCAD_F3D_REPORTED, else the `f3d-reported` folder beside
MITCAD_F3D_CORPUS. Its import once ended in a "Stored bodies" step that
replaced every body: two text sketches were refused (a text's id number
taken by a linked curve's new point), the stored screw came in as an open
sheet (two thread flanks with a tangential line component not read) so the
file seemed to have two solids against the replay's three, and the texts
drawn in the design's context on faces of the moved jaw and screw lay
0.7 mm off those faces (their frames are in the root's coordinates), so
their cuts missed the bodies.

Imported with its JSON report (`mitcad-cli import-f3d --report`):

- no item falls back or comes in partial, and the replay is not replaced
  by the stored bodies; each final body is the file's within 1e-6 of its
  volume, the screw among them;
- the text sketches on the screw lie on its faces, every linked curve a
  projection, and the jaw's groove follows the base's channel: its eight
  linked curves are projections;
- no stored-body step brings a body to the file's state: the base's text
  cut, a two-line text wrapped in a box, is laid out as the file lays it
  out (mitcad#3554: a line whose outlines overrun the box a little stays
  whole, the lines align with each other by their advances and the block by
  the outlines of the lines that fit), where it once deviated by up to
  0.4 mm and a base feature brought the base to the file's state after it.

Then the changes are made on the imported design, all of them in one opening
(`mitcad-cli run --open`, parameter_changes.py), each taken back before the
next, every feature recomputing without an error but the ones named; taken
back, the bodies are the opened design's again:

- the jaw's height 25 -> 30 mm makes the jaw larger;
- the clearance 0.3 -> 0.5 mm changes the jaw (the base's hole is then
  wider than its thread's minor diameter, the thread fills the band, and
  the base's end face joined with the band's end keeps its name, so the
  chamfer and the rounding find their edges);
- the base's thickness 8 -> 10 mm makes the base larger (the rectangle on
  the groove offset's corner moves with it, so the jaw keeps its regions
  and the Jaw sketch its face);
- the screw's diameter 12 -> 14 mm widens the base's hole, and the two M12
  threads in the base and the jaw fail with their misfit in words: the
  file keeps the thread's size as its own, it does not follow the hole;
- the base's length 120 -> 144 mm, the jaw's thickness 12 -> 14.4 mm and
  the base's width 60 -> 72 mm (each +20 %, mitcad#3771) rebuild with no
  failed feature: the Jaw sketch's outline hangs on four fixed lines the
  file keeps on its face's outline beside the linked ones, copies of
  earlier projections whose link was lost, which now follow the same
  edges, so the jaw stays at the groove's end and centred on the base
  (Fillet3 and Fillet4 find their edges); the base's end face, in pieces
  around the islands of its text's letters, numbers its main piece
  otherwise when the base is wider, and the chamfer and the rounding find
  their edges on the piece that meets the face they name. The base grows
  with its length and width, the jaw's end moves with the groove's (its
  centre with the base's length, its box's end with the thickness), and
  the jaw stays as wide as the base and centred on it.

The changes run in two tests (`--part`, mitcad#6052: one test of them all,
an opening for each, took 156 s in the bundle checks):

- `changes`, every bundle check: the jaw's height, the clearance and the
  base's length, on the design opened with the import's own results
  (`import-f3d --result-store`), as the application opens an import;
- `more`, twice a day: the base's thickness, the jaw's thickness, the base's
  width and the screw's diameter, on the saved design opened without them,
  every feature evaluated again: the bodies are the import's within 1e-6.

Skipped when the folder or the design is not there.

  python3 f3d-reported-context-texts-test.py --cli <mitcad-cli> --work <folder> [--part changes|more]
"""

import argparse
import hashlib
import json
import os
import shutil
import sys

from parameter_changes import differing_volumes, failed_features, import_design, run_changes

DESIGN = "ecd3b2a7"  # the vise
SKIP = "f3d reported context texts: skipped"
VOLUME_TOLERANCE = 1e-6
JAW = "Sliding Jaw"
BASE = "Base"
# The screw's threads, whose size the file keeps as its own, fail with the
# misfit in words when its hole grows: the words and how many features.
MISFIT = {"Thread1": (["does not fit its hole", "does not follow the hole"], 2)}
# Each part's changes: the label, the parameters and the features that must
# fail ({name: (the words of its error, how many features of that name)}).
PARTS = {
    "changes": [
        ("jaw-height-30", [("jaw_h", "30 mm")], {}),
        ("clearance-0.5", [("clr", "0.5 mm")], {}),
        ("base-length-144", [("base_l", "144 mm")], {}),
    ],
    "more": [
        ("base-thickness-10", [("base_t", "10 mm")], {}),
        ("jaw-thickness-14.4", [("jaw_t", "14.4 mm")], {}),
        ("base-width-72", [("base_w", "72 mm")], {}),
        ("screw-diameter-14", [("screw_d", "14 mm")], MISFIT),
    ],
}


def content_id(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()[:8]


def folder():
    reported = os.environ.get("MITCAD_F3D_REPORTED", "")
    if reported:
        return reported
    corpus = os.environ.get("MITCAD_F3D_CORPUS", "")
    if not corpus:
        return ""
    return os.path.join(os.path.dirname(os.path.abspath(corpus)), "f3d-reported")


def find(root, suffix, wanted):
    for here, _, files in os.walk(root):
        for name in sorted(files):
            if name.lower().endswith(suffix):
                path = os.path.join(here, name)
                if content_id(path) == wanted:
                    return path
    return None


def volumes(report):
    """The volumes of a document report's bodies by their names."""
    return {str(b.get("name")): float(b.get("volume", 0.0)) for b in report.get("bodies", [])}


def boxes(report):
    """The centres and boxes (`{"min", "max"}`) of a document report's
    bodies by their names, in their components' coordinates."""
    return {str(b.get("name")): (b.get("center") or [0.0, 0.0, 0.0],
                                 b.get("bbox") or {"min": [0.0] * 3, "max": [0.0] * 3})
            for b in report.get("bodies", [])}


def check_import(report, failures):
    """The import's items, bodies and notes."""
    items = report.get("items", [])
    outcomes = {}
    for item in items:
        outcomes[item.get("outcome")] = outcomes.get(item.get("outcome"), 0) + 1
    print(f"note the items: {json.dumps(outcomes, sort_keys=True)}")
    for item in items:
        if item.get("outcome") in ("fallback", "partial"):
            failures.append(f"item {item.get('index')} {item.get('name')} is {item.get('outcome')}: "
                            f"{item.get('note')}")
    if report.get("replay_result") == "replaced":
        failures.append(f"the stored bodies replace the replay: {report.get('replay_message')}")
    bodies = report.get("bodies", [])
    if len(bodies) != 3:
        failures.append(f"{len(bodies)} final bodies compared with the file's, not 3")
    for body in bodies:
        difference = body.get("volume_difference")
        if difference is None or abs(float(difference)) > VOLUME_TOLERANCE:
            failures.append(f"{body.get('mitcad')}: volume {body.get('mitcad_volume')} against the "
                            f"file's {body.get('file_volume')}")
    notes = {item.get("index"): str(item.get("note") or "") for item in items}
    # The screw's two text sketches and the jaw's groove.
    for index, linked in ((45, 26), (47, 6), (13, 8)):
        note = notes.get(index, "")
        if "fixed plane" in note or "kept as fixed" in note:
            failures.append(f"item {index}: {note}")
        if f"{linked} linked curves as projections" not in note:
            failures.append(f"item {index}: not {linked} linked curves as projections: {note}")
    # The Jaw sketch (mitcad#3771): its four linked curves follow the face's
    # outline, and so do the four fixed copies the jaw's outline hangs on.
    jaw_note = notes.get(15, "")
    for words in ("4 linked curves as projections",
                  "4 fixed curves lying on linked curves follow the same edges"):
        if words not in jaw_note:
            failures.append(f"item 15 (the Jaw sketch): not \"{words}\": {jaw_note}")
    # No stored-body step in the timeline (mitcad#3554: the base's text cut
    # once deviated from the file's and a base feature brought the base to
    # the file's state after it).
    for warning in report.get("warnings", []):
        if "brings the bodies that differ" in str(warning):
            failures.append(f"a stored-body step: {warning}")


def check_failures(label, report, expected, failures):
    """Every feature of the report after a change recomputes without an
    error but those `expected` names, which must fail so."""
    failed = {}
    for name, error in failed_features(report):
        words, _ = expected.get(name, (None, 0))
        if words is not None and all(w in error for w in words):
            failed[name] = failed.get(name, 0) + 1
            print(f"note {label}: {name} fails as expected: {error[:300]}")
        else:
            failures.append(f"{label}: {name} fails: {error}")
    for name in sorted(n for n, (_, count) in expected.items() if failed.get(n, 0) != count):
        failures.append(f"{label}: {name} does not fail as the test expects (update the test "
                        f"if it now rebuilds)")


def spans_the_base(label, places, failures):
    """The jaw spans the base's width (its box's y the base's)."""
    if JAW in places and BASE in places:
        ys = [places[JAW][1][end][1] for end in ("min", "max")]
        base_ys = [places[BASE][1][end][1] for end in ("min", "max")]
        if any(abs(a - b) > 1e-3 for a, b in zip(ys, base_ys)):
            failures.append(f"{label}: the jaw spans y {ys}, the base y {base_ys}")


def check_change(label, before, after, failures):
    """What the change `label` does to the bodies: the reports as opened and
    after it."""
    base, got = volumes(before), volumes(after)
    start, places = boxes(before), boxes(after)
    print(f"note {label}: {got}")
    jaw, plate = got.get(JAW, 0.0), got.get(BASE, 0.0)
    if label == "jaw-height-30":
        if not jaw > base[JAW] * (1 + VOLUME_TOLERANCE):
            failures.append(f"the jaw's height 30 mm does not make the jaw larger: {jaw}")
    elif label == "clearance-0.5":
        # The clearance 0.3 -> 0.5 mm widens the base's hole past its thread's
        # minor diameter: the thread fills the band, whose flat end the next
        # rounding joins with the base's end face, which keeps its name
        # (mitcad#3554), so that the chamfer and the rounding find its edges.
        if abs(jaw - base[JAW]) <= base[JAW] * VOLUME_TOLERANCE:
            failures.append("the clearance 0.5 mm does not change the jaw")
    elif label == "base-thickness-10":
        # The base's thickness 8 -> 10 mm moves the channel, and the groove's
        # offset with it, 2 mm up; the rectangle standing on the offset's
        # corner moves along (mitcad#3554), the jaw's extrusion keeps its
        # regions and the Jaw sketch its face.
        if not plate > base[BASE]:
            failures.append(f"the base's thickness 10 mm does not make the base larger: {plate}")
    # mitcad#3771: the Jaw sketch's outline hangs on four fixed lines the
    # file keeps on its face's outline beside the linked ones (copies of
    # earlier projections whose link was lost); they follow the same edges,
    # so the jaw stays at the groove's end and centred on the base when the
    # base's length or width or the jaw's thickness changes (each +20 %), and
    # Fillet3 and Fillet4 find their edges (before, the jaw stayed where the
    # fixed lines were, the faces Fillet3's edges ran between no longer met).
    # The base's end face, in pieces around the islands of its text's
    # letters, numbers its main piece otherwise when the base is wider;
    # Chamfer1 and Fillet3 of the base find their edges on the piece that
    # meets the face they name.
    elif label == "base-length-144":
        if not plate > base[BASE]:
            failures.append(f"the base's length 144 mm does not make the base larger: {plate}")
        # The jaw's plate, most of its volume, moves 24 mm with the groove's
        # end; the groove alone grown 24 mm moves its centre less than half
        # of that.
        if JAW in places and not places[JAW][0][0] - start[JAW][0][0] > 12.0:
            failures.append(f"the base's length 144 mm does not move the jaw with the groove's end: "
                            f"its centre {start[JAW][0]} -> {places[JAW][0]}")
    elif label == "jaw-thickness-14.4":
        if not jaw > base[JAW] * (1 + VOLUME_TOLERANCE):
            failures.append(f"the jaw's thickness 14.4 mm does not make the jaw larger: {jaw}")
        # The groove is 2.4 mm shorter (base_l - jaw_t - 15 mm); the jaw ends
        # where it ends, not 2.4 mm beyond it.
        if JAW in places:
            moved = places[JAW][1]["max"][0] - start[JAW][1]["max"][0]
            if abs(moved + 2.4) > 1e-3:
                failures.append(f"the jaw's thickness 14.4 mm moves the jaw's end by {moved:.4f} mm, "
                                f"not with the groove's end (-2.4 mm)")
    elif label == "base-width-72":
        if not plate > base[BASE]:
            failures.append(f"the base's width 72 mm does not make the base larger: {plate}")
        # As opened, the jaw spans the base's width; so it does when both are
        # 12 mm wider.
        spans_the_base("as opened", start, failures)
        spans_the_base("with the base's width 72 mm", places, failures)
    elif label == "screw-diameter-14":
        # The holes in the base and the jaw grow with the screw.
        if not plate < base[BASE]:
            failures.append(f"the screw's diameter 14 mm does not widen the base's hole: {plate}")
    else:
        failures.append(f"{label}: the test does not say what the change does")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", choices=sorted(PARTS), default="changes")
    options = parser.parse_args()
    root = folder()
    if not root or not os.path.isdir(root):
        print(f"{SKIP} (MITCAD_F3D_REPORTED is not set and no f3d-reported folder is beside "
              f"MITCAD_F3D_CORPUS)")
        return 0
    design = find(root, ".f3d", DESIGN)
    if design is None:
        print(f"{SKIP} (no design {DESIGN} under {root})")
        return 0
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    # The import's results for the opening (`changes`), empty at the start.
    store = None
    if options.part == "changes":
        store = os.path.join(work, "results")
        shutil.rmtree(store, ignore_errors=True)
        os.makedirs(store, exist_ok=True)

    imported, report = import_design(options.cli, work, design, store)
    if imported is None:
        print(f"FAIL {report}")
        return 1
    failures = []
    check_import(report, failures)

    changes = PARTS[options.part]
    ran, why = run_changes(options.cli, work, imported, [(label, sets) for label, sets, _ in changes],
                           store)
    if ran is None:
        failures.append(why)
    else:
        opened, after, back = ran
        base = volumes(opened)
        print(f"note the design as opened: {base}")
        for name, error in failed_features(opened):
            failures.append(f"as opened: {name} fails: {error}")
        off = differing_volumes(base.values(), [float(b.get("mitcad_volume") or 0.0)
                                                for b in report.get("bodies", [])], VOLUME_TOLERANCE)
        if off:
            failures.append(f"the design opened has other bodies than the import: {off}")
        if JAW not in base or BASE not in base:
            failures.append(f"no body {JAW} or {BASE} in the design as opened: {sorted(base)}")
        else:
            for label, _, expected in changes:
                check_failures(label, after[label], expected, failures)
                check_change(label, opened, after[label], failures)
        off = differing_volumes(volumes(back).values(), base.values(), VOLUME_TOLERANCE)
        if off:
            failures.append(f"the changes taken back leave other bodies: {off}")

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   the vise imports parametric with no stored-body step and its changes rebuild as "
          f"expected ({', '.join(label for label, _, _ in changes)})")
    return 0


if __name__ == "__main__":
    sys.exit(main())
