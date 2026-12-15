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

Then each change is run on the imported design (`mitcad-cli run --open`),
every feature recomputing without an error but the ones named:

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

The `info` runs and every `run --open` share one result store in the work
folder (`--result-store`, mitcad#4857): each opening of the imported design
recomputed all of it before its change; now the first one evaluates and
stores the results, the others restore them, and each change evaluates only
the features that read its parameter and those after them. Each change's
notes say how many features were restored and evaluated and how long its
step took. Results of another build are never restored (the store's build
id).

Skipped when the folder or the design is not there.

  python3 f3d-reported-context-texts-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys

DESIGN = "ecd3b2a7"  # the vise
SKIP = "f3d reported context texts: skipped"
VOLUME_TOLERANCE = 1e-6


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


def run(command):
    done = subprocess.run(command, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    return done.returncode, done.stdout or "", done.stderr or ""


def volumes(report):
    """The volumes of a document report's bodies by their names."""
    return {str(b.get("name")): float(b.get("volume", 0.0)) for b in report.get("bodies", [])}


def store_notes(label, err):
    """The result store's line and the steps' times of a run (on standard
    error with --json), as notes."""
    for line in err.splitlines():
        if line.startswith("Result store:") or line.startswith("Timing steps"):
            print(f"note {label}: {line.strip()}")


def boxes(report):
    """The centres and boxes (`{"min", "max"}`) of a document report's
    bodies by their names, in their components' coordinates."""
    return {str(b.get("name")): (b.get("center") or [0.0, 0.0, 0.0],
                                 b.get("bbox") or {"min": [0.0] * 3, "max": [0.0] * 3})
            for b in report.get("bodies", [])}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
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

    imported = os.path.join(work, "imported.mitcad")
    report_path = os.path.join(work, "report.json")
    status, out, err = run([options.cli, "import-f3d", design, "--save", imported,
                            "--report", report_path, "--hang-limit", "600"])
    with open(os.path.join(work, "import-output.txt"), "w", encoding="utf-8") as f:
        f.write(out + err)
    if status != 0:
        print(f"FAIL the import failed ({status}):\n{(out + err)[-4000:]}")
        return 1
    with open(report_path, encoding="utf-8") as f:
        report = json.load(f)["designs"][0]

    failures = []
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

    shapes = {}
    # One result store for the openings of the imported design (mitcad#4857),
    # empty at the start: the first opening fills it.
    store = os.path.join(work, "results")
    shutil.rmtree(store, ignore_errors=True)
    os.makedirs(store, exist_ok=True)

    def change(label, sets, expected=None):
        """The design after the parameter changes `sets`: each feature
        recomputes without an error but those `expected` names (a feature's
        name: the words its error must hold and how many features of that name
        fail), which must fail so."""
        expected = dict(expected or {})
        script = [{"cmd": "set_parameter", "name": n, "value": v} for n, v in sets]
        script_path = os.path.join(work, f"{label}.script.json")
        with open(script_path, "w", encoding="utf-8") as f:
            json.dump(script, f)
        status, out, err = run([options.cli, "run", script_path, "--open", imported,
                                "--save", os.path.join(work, f"{label}.mitcad"), "--json",
                                "--result-store", store, "--timings"])
        store_notes(label, err)
        with open(os.path.join(work, f"{label}.json"), "w", encoding="utf-8") as f:
            f.write(out)
        if status != 0:
            failures.append(f"{label}: run failed ({status}): {err[-2000:]}")
            return None
        # (With --timings the document's report is under "report".)
        after = json.loads(out)
        after = after.get("report", after)
        failed = {}
        for feature in (after.get("timeline") or {}).get("features", []):
            if feature.get("status") != "error":
                continue
            name, error = str(feature.get("name")), str(feature.get("error"))
            words, _ = expected.get(name, (None, 0))
            if words is not None and all(w in error for w in words):
                failed[name] = failed.get(name, 0) + 1
                print(f"note {label}: {name} fails as expected: {error[:300]}")
            else:
                failures.append(f"{label}: {name} fails: {error}")
        for name in sorted(n for n, (_, count) in expected.items() if failed.get(n, 0) != count):
            failures.append(f"{label}: {name} does not fail as the test expects (update the test "
                            f"if it now rebuilds)")
        got = volumes(after)
        shapes[label] = boxes(after)
        print(f"note {label}: {got}")
        return got

    status, out, err = run([options.cli, "info", imported, "--json", "--result-store", store])
    store_notes("info", err)
    if status != 0:
        print(f"FAIL info failed ({status}):\n{(out + err)[-4000:]}")
        return 1
    base = volumes(json.loads(out))
    print(f"note the design as imported: {base}")
    jaw = "Sliding Jaw"
    if jaw not in base:
        failures.append(f"no body {jaw} in the design as imported: {sorted(base)}")
    else:
        taller = change("jaw-height-30", [("jaw_h", "30 mm")])
        if taller is not None and not taller.get(jaw, 0.0) > base[jaw] * (1 + VOLUME_TOLERANCE):
            failures.append(f"the jaw's height 30 mm does not make the jaw larger: {taller.get(jaw)}")
        # The clearance 0.3 -> 0.5 mm widens the base's hole past its thread's
        # minor diameter: the thread fills the band, whose flat end the next
        # rounding joins with the base's end face, which keeps its name
        # (mitcad#3554), so that the chamfer and the rounding find its edges.
        clearance = change("clearance-0.5", [("clr", "0.5 mm")])
        if clearance is not None and abs(clearance.get(jaw, 0.0) - base[jaw]) <= base[jaw] * VOLUME_TOLERANCE:
            failures.append("the clearance 0.5 mm does not change the jaw")
        # The base's thickness 8 -> 10 mm moves the channel, and the groove's
        # offset with it, 2 mm up; the rectangle standing on the offset's
        # corner moves along (mitcad#3554), the jaw's extrusion keeps its
        # regions and the Jaw sketch its face.
        thick = change("base-thickness-10", [("base_t", "10 mm")])
        if thick is not None and "Base" in base and not thick.get("Base", 0.0) > base["Base"]:
            failures.append(f"the base's thickness 10 mm does not make the base larger: "
                            f"{thick.get('Base')}")
        # mitcad#3771: the Jaw sketch's outline hangs on four fixed lines the
        # file keeps on its face's outline beside the linked ones (copies of
        # earlier projections whose link was lost); they follow the same
        # edges, so the jaw stays at the groove's end and centred on the base
        # when the base's length or width or the jaw's thickness changes
        # (each +20 %), and Fillet3 and Fillet4 find their edges (before, the
        # jaw stayed where the fixed lines were, the faces Fillet3's edges ran
        # between no longer met). The base's end face, in pieces around the
        # islands of its text's letters, numbers its main piece otherwise
        # when the base is wider; Chamfer1 and Fillet3 of the base find their
        # edges on the piece that meets the face they name.
        status, out, err = run([options.cli, "info", imported, "--json", "--result-store",
                                store])
        start = boxes(json.loads(out)) if status == 0 else {}
        longer = change("base-length-144", [("base_l", "144 mm")])
        if longer is not None and "Base" in base and not longer.get("Base", 0.0) > base["Base"]:
            failures.append(f"the base's length 144 mm does not make the base larger: "
                            f"{longer.get('Base')}")
        # The jaw's plate, most of its volume, moves 24 mm with the groove's
        # end; the groove alone grown 24 mm moves its centre less than half
        # of that.
        after = shapes.get("base-length-144", {})
        if jaw in start and jaw in after and not after[jaw][0][0] - start[jaw][0][0] > 12.0:
            failures.append(f"the base's length 144 mm does not move the jaw with the groove's end: "
                            f"its centre {start[jaw][0]} -> {after[jaw][0]}")
        wider = change("jaw-thickness-14.4", [("jaw_t", "14.4 mm")])
        if wider is not None and not wider.get(jaw, 0.0) > base[jaw] * (1 + VOLUME_TOLERANCE):
            failures.append(f"the jaw's thickness 14.4 mm does not make the jaw larger: "
                            f"{wider.get(jaw)}")
        # The groove is 2.4 mm shorter (base_l - jaw_t - 15 mm); the jaw ends
        # where it ends, not 2.4 mm beyond it.
        after = shapes.get("jaw-thickness-14.4", {})
        if jaw in start and jaw in after:
            moved = after[jaw][1]["max"][0] - start[jaw][1]["max"][0]
            if abs(moved + 2.4) > 1e-3:
                failures.append(f"the jaw's thickness 14.4 mm moves the jaw's end by {moved:.4f} mm, "
                                f"not with the groove's end (-2.4 mm)")
        broader = change("base-width-72", [("base_w", "72 mm")])
        if broader is not None and "Base" in base and not broader.get("Base", 0.0) > base["Base"]:
            failures.append(f"the base's width 72 mm does not make the base larger: "
                            f"{broader.get('Base')}")
        # As imported, the jaw spans the base's width (its box's y the
        # base's); so it does when both are 12 mm wider.
        after = shapes.get("base-width-72", {})
        for state, label in ((start, "as imported"), (after, "with the base's width 72 mm")):
            if jaw in state and "Base" in state:
                ys = [state[jaw][1][end][1] for end in ("min", "max")]
                base_ys = [state["Base"][1][end][1] for end in ("min", "max")]
                if any(abs(a - b) > 1e-3 for a, b in zip(ys, base_ys)):
                    failures.append(f"{label}: the jaw spans y {ys}, the base y {base_ys}")
        # The screw's diameter 12 -> 14 mm: the holes in the base and the jaw
        # grow, and their M12 threads, whose size the file keeps as its own
        # (it does not follow the hole), fail with the misfit in words.
        misfit = ["does not fit its hole", "does not follow the hole"]
        thicker = change("screw-diameter-14", [("screw_d", "14 mm")], {"Thread1": (misfit, 2)})
        if thicker is not None and "Base" in base and not thicker.get("Base", 0.0) < base["Base"]:
            failures.append(f"the screw's diameter 14 mm does not widen the base's hole: "
                            f"{thicker.get('Base')}")

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   the vise imports parametric with no stored-body step and its changes rebuild as expected")
    return 0


if __name__ == "__main__":
    sys.exit(main())
