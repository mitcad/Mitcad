# SPDX-License-Identifier: MIT
"""Joins that start on a face, an offset of a projected line, an older
profile and a join of three bodies in a reported design (mitcad#3766; never
committed).

The design, a printable chain link, is found by its content id (the first
8 hex digits of its SHA-256) under MITCAD_F3D_REPORTED, else the
`f3d-reported` folder beside MITCAD_F3D_CORPUS. Its extrusions are of an
older class version; most of them join material that starts on a face of
the link. Before mitcad#3766 they came in as the file's bodies:

- the decoder read the start face's reference as the operation, so the
  joins came in as new bodies, which no state of the history has, and a
  combine after them found nothing to join;
- an extrusion that starts on one face and goes up to another went up to
  the face it starts on;
- an offset of a projected line came out on the other side of it (the
  projection turns the line to run as its edge), so the sketch did not
  solve to the file's;
- a profile made before a line of its loop was shortened selected a
  sliver outside the loop;
- a join of three bodies whose step the history keeps beside its result
  was not taken for the file's.

- a rounding of five edges, one of them a knife edge between the link's top
  and the concave cylinder of a pin's pocket, built a shape that is not
  valid on the replay's body: the kernel's analytic rounding took the ball
  on the side of the edge the coordinates' noise favoured (mitcad#3887, the
  OCCT port's patch 3887).
- the join of the link with its mirror image failed: the mirrored copy of
  the replay's link was not valid (its notched boss's face, whose wire
  passes a point of its rim twice, was walked from the other end by the
  kernel's checker; mitcad#3897, the OCCT port's patch 3897).
- that join, whose target and tools are found with the history, kept the
  mirror image: the history keeps a consumed tool as it was, so it matched
  as well as the file's join, which consumes it (its keep-tools flag), and
  a stored-bodies step at the end took the image out (mitcad#3925).

Imported with its JSON report (`mitcad-cli import-f3d --report`), every item
is parametric (`KNOWN` names an item still expected to fall back, with the
words of its note: none now), no item is partial, the import ends without a
stored-bodies step and the design is one body. Then each named size parameter is raised by 20 % on the imported
design (`mitcad-cli run --open`): every feature recomputes without an error,
the design stays one body, and the sizes the link's body follows
(`CHANGES_VOLUME`) change its volume.

Skipped when the folder or the design is not there.

  python3 f3d-reported-start-face-joins-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import subprocess
import sys

DESIGN = "ad441792"  # the chain link
# The items mitcad#3766 brought in parametric.
PARAMETRIC = ["Extrude3", "Extrude2", "Extrude4", "Extrude5", "Sketch4", "Extrude10",
              "Extrude12", "Extrude15", "Extrude13",
              # mitcad#3887: the rounding with the knife edge.
              "Fillet3",
              # mitcad#3897: the mirror of the link and their join.
              "Mirror2", "Combine1"]
# Items still expected to fall back, with the words of their notes: none since
# the join of the link with its mirror image (Combine1) joins on the replay's
# own bodies (mitcad#3897).
KNOWN = {}
# The named size parameters, each raised by 20 %.
CHANGES = [
    ("internal_width", "14.4 mm"),
    ("internal_height", "8.4 mm"),
    ("min_radius_curve", "36 mm"),
    ("link_length", "14.4 mm"),
    ("clearance", "0.24 mm"),
]
# The sizes whose change changes the link's volume since its rounding and its
# join with its mirror image are parametric (mitcad#3887, mitcad#3897:
# 1201.06 mm3 as imported; internal_width 1258.28, internal_height 1313.68,
# link_length 1340.97, clearance 1201.40). min_radius_curve drives no
# geometry: no dimension or parameter of the design uses it.
CHANGES_VOLUME = {"internal_width", "internal_height", "link_length", "clearance"}
SKIP = "f3d reported start face joins: skipped"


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
    by_name = {str(item.get("name")): item for item in items}
    for item in items:
        name, outcome, note = str(item.get("name")), item.get("outcome"), str(item.get("note") or "")
        if outcome == "partial":
            failures.append(f"item {item.get('index')} {name} is partial: {note}")
        elif outcome == "fallback":
            if name in KNOWN and KNOWN[name] in note:
                print(f"note {name} falls back as the test expects: {note[:300]}")
            else:
                failures.append(f"item {item.get('index')} {name} falls back: {note}")
    for name in PARAMETRIC:
        outcome = by_name.get(name, {}).get("outcome")
        if outcome != "parametric":
            failures.append(f"{name} is {outcome}, not parametric")
    for name in KNOWN:
        if by_name.get(name, {}).get("outcome") != "fallback":
            failures.append(f"{name} does not fall back as the test expects (update the test, "
                            f"and check that the parameter changes now change the bodies)")
    # No stored-bodies step at the end (mitcad#3925): the join with the
    # mirror image consumes the image, as the file's flag says, so the
    # replay's bodies are the stored design's.
    if report.get("replaced") or report.get("replay_result") == "replaced":
        failures.append(f"the import ends in a stored-bodies step: "
                        f"{report.get('replay_message')} ({json.dumps(report.get('replaced'))})")
    if report.get("extra_bodies"):
        failures.append(f"replayed bodies the file does not store: {report.get('extra_bodies')}")

    def change(name, value):
        """The design after the change: each feature recomputes without an
        error."""
        label = f"{name}-{value.split()[0]}"
        script = [{"cmd": "set_parameter", "name": name, "value": value}]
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
        for feature in (after.get("timeline") or {}).get("features", []):
            if feature.get("status") == "error":
                failures.append(f"{label}: {feature.get('name')} fails: {feature.get('error')}")
        got = volumes(after)
        print(f"note {label}: {got}")
        if len(got) != 1:
            failures.append(f"{label}: {len(got)} bodies, not the link's one")
        return got

    status, out, err = run([options.cli, "info", imported, "--json"])
    if status != 0:
        print(f"FAIL info failed ({status}):\n{(out + err)[-4000:]}")
        return 1
    as_imported = volumes(json.loads(out))
    print(f"note the design as imported: {as_imported}")
    if len(as_imported) != 1:
        failures.append(f"the design as imported has {len(as_imported)} bodies, not the link's one")
    for name, value in CHANGES:
        got = change(name, value)
        if got is not None and name in CHANGES_VOLUME and \
                abs(sum(got.values()) - sum(as_imported.values())) < 1e-3:
            failures.append(f"{name} {value}: the bodies' volume does not change "
                            f"({sum(as_imported.values()):.3f} mm3)")

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("ok   the chain link's joins import parametric and its parameter changes rebuild")
    return 0


if __name__ == "__main__":
    sys.exit(main())
