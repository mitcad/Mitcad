# SPDX-License-Identifier: MIT
"""A reported winged knob imports with every item parametric, and each of
its named parameters raised by 20 % rebuilds without a failed feature
(mitcad#3765; never committed).

The design is found by its content id (the first 8 hex digits of its
SHA-256) under MITCAD_F3D_REPORTED, else the `f3d-reported` folder beside
MITCAD_F3D_CORPUS. Its import once ended in the stored bodies with three
items not read:

- the first sketch's tangent distance from a polygon's corner inside a
  circle to the circle (a ring's wall) was refused: a tangent distance was
  read between a circle and a line only (now also a point, or another
  circle, on the side the file's sketch shows);
- a thin extrusion whose profile is a sketch curve, up to a face with an
  offset, fell back: the profile slot naming sketch curves was not read,
  and the offset, which the file takes along the face's outward normal,
  went the wrong way where the face faces the profile;
- the rounding of the wings' and the hub's top edges timed out: its
  contours ran on through the wings' tips, where the cap's rim pinches the
  body to a line, and the approximation of a stripe walked past its edge's
  end left the guide it had walked on (OCCT port patch 3765); then the
  rounding that matched its state within 4.6e-5 was cut short when the
  closer definitions tried after it used up the item's time (it is now
  taken in a time of its own).

The cap's profile, drawn on a plane through the axis, follows the wings'
sketch: its radius line is linked to the wings' radius line, and its outer
line and its bore end on lone points where the wings' tip arc and the hole
circle cross its plane, which the import makes linked sections of those
curves (the file keeps no link on points: inferred from where they lie).

Imported with its JSON report (`mitcad-cli import-f3d --report`): no item
falls back or comes in partial, the replay is not replaced by the stored
bodies, and the final body is the file's within 1e-4 of its volume.

Then each change is run on the imported design (`mitcad-cli run --open`),
every feature recomputing without an error but the ones named:

- the bolt's diameter 8 -> 9.6 mm (the hole and the cap's bore follow it)
  and the hole's size itself 20 % larger make the body smaller;
- the nut's height 6.5 -> 7.8 mm changes the body;
- the largest diameter 240 -> 288 mm leaves it as it was: it only caps the
  wings' radius, which stays below it;
- the nut's width 13 -> 15.6 mm makes the knob wider (the wings' radius
  and the cap with it), but the rounding of the top's edges fails (not
  solved, mitcad#3765): on one wing's half OCCT's walk along the tip's
  edge flags a twist at three full-width sections where it starts over the
  torus's crest, and the stripe is refused as a twisted surface, with and
  without port patch 3765. The test expects that failure until it
  rebuilds.

Skipped when the folder or the design is not there.

  python3 f3d-reported-3765-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys

DESIGN = "23d9f86a"  # the winged knob
SKIP = "f3d reported 3765: skipped"
VOLUME_TOLERANCE = 1e-4
CHANGE = 1e-6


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


def total_volume(report):
    """The sum of a document report's body volumes."""
    return sum(float(b.get("volume", 0.0)) for b in report.get("bodies", []))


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
    if len(bodies) != 1:
        failures.append(f"{len(bodies)} final bodies compared with the file's, not 1")
    for body in bodies:
        difference = body.get("volume_difference")
        if difference is None or abs(float(difference)) > VOLUME_TOLERANCE:
            failures.append(f"{body.get('mitcad')}: volume {body.get('mitcad_volume')} against the "
                            f"file's {body.get('file_volume')}")

    def change(label, sets, expected=None):
        """The design's total volume after the parameter changes `sets`, each
        feature recomputing without an error but those `expected` names (a
        feature's name: the words its error must hold), which must fail so."""
        expected = dict(expected or {})
        script = [{"cmd": "set_parameter", "name": n, "value": v} for n, v in sets]
        script_path = os.path.join(work, f"{label}.script.json")
        with open(script_path, "w", encoding="utf-8") as f:
            json.dump(script, f)
        status, out, err = run([options.cli, "run", script_path, "--open", imported,
                                "--save", os.path.join(work, f"{label}.mitcad"), "--json"])
        with open(os.path.join(work, f"{label}.json"), "w", encoding="utf-8") as f:
            f.write(out)
        if status != 0:
            failures.append(f"{label}: run failed ({status}): {err[-2000:]}")
            return None
        after = json.loads(out)
        failed = set()
        for feature in (after.get("timeline") or {}).get("features", []):
            if feature.get("status") != "error":
                continue
            name, error = str(feature.get("name")), str(feature.get("error"))
            words = expected.get(name)
            if words is not None and all(w in error for w in words):
                failed.add(name)
                print(f"note {label}: {name} fails as expected: {error[:300]}")
            else:
                failures.append(f"{label}: {name} fails: {error}")
        for name in sorted(set(expected) - failed):
            failures.append(f"{label}: {name} does not fail as the test expects (update the test "
                            f"if it now rebuilds)")
        got = total_volume(after)
        print(f"note {label}: {got:.4f}")
        return got

    status, out, err = run([options.cli, "info", imported, "--json"])
    if status != 0:
        print(f"FAIL info failed ({status}):\n{(out + err)[-4000:]}")
        return 1
    base = total_volume(json.loads(out))
    print(f"note the design as imported: {base:.4f}")
    if base <= 0.0:
        failures.append("the design as imported has no volume")
    else:
        smaller = (("bolt-diameter-9.6", [("bolt_diameter", "9.6 mm")]),
                   ("hole-size-120", [("_hole_size", "(bolt_diameter + 0.23 mm) * 1.2")]))
        for label, sets in smaller:
            got = change(label, sets)
            if got is not None and not got < base * (1 - CHANGE):
                failures.append(f"{label}: the body is not smaller: {got} against {base}")
        got = change("nut-height-7.8", [("nut_height", "7.8 mm")])
        if got is not None and abs(got - base) <= base * CHANGE:
            failures.append(f"nut-height-7.8: the body does not change: {got}")
        # Not solved (mitcad#3765): the rounding of the top's edges is
        # refused as a twisted surface on one wing's half.
        got = change("nut-width-15.6", [("nut_width", "15.6 mm")],
                     {"Fillet3": ["fillet failed"]})
        if got is not None and not got > base * (1 + CHANGE):
            failures.append(f"nut-width-15.6: the knob is not larger: {got} against {base}")
        got = change("max-diameter-288", [("max_diameter", "288 mm")])
        if got is not None and abs(got - base) > base * CHANGE:
            failures.append(f"max-diameter-288: the body changes ({got} against {base}), though "
                            f"the wings' radius stays below the cap")

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   the winged knob imports parametric and its parameter changes rebuild")
    return 0


if __name__ == "__main__":
    sys.exit(main())
