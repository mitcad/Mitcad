# SPDX-License-Identifier: MIT
"""The .f3z import of a reported assembly package (mitcad#2449; never
committed): a diagnosis script, not a test.

No ctest runs it (mitcad#2738): it imports the whole package (in a release
check about 26 minutes and 5 GB with --compare-serial), and a count over a
package whose import is not finished is a measurement, not a test. Run it
by hand or as an approved diagnosis run; its counts go into the package's
journal. Each count is printed beside the state last recorded (the
*_AT_MOST and *_AT_LEAST values below); none of them fails the run. The
exit status is 1 only where nothing can be counted (the package's or the
STEP file's import failed). Each fix it followed has a narrow test of its
own on one document or a synthetic case (mitcad#2738's commit lists them).

The package (83 designs: the top design and the documents it places,
several levels deep) and the STEP export of the same assembly are kept
outside the repository, in the reported `.f3d` designs' folder
(MITCAD_F3D_REPORTED, else the `f3d-reported` folder beside
MITCAD_F3D_CORPUS), found anywhere under it by their content ids (the first
8 hex digits of their SHA-256).

The package is imported with mitcad-cli import-f3d (saved, with its JSON
report) and the STEP file with mitcad-cli import (its assembly as
components); `mitcad-cli info --properties` gives each placed body of both
in design coordinates. Then it reports (what is said to "must" or "at most"
below is the state looked for; a count past it is printed as a finding):

- light bulbs: every document's sketches have the file's light bulb (none
  unknown), and every sketch and construction feature copied into the
  components of other documents is shown or hidden as in its document's
  own import (`light_bulbs.copies_differ`): before, the copies showed every
  sketch a document hides; every document's construction features have the
  file's light bulb too, and the saved design shows no more of them than
  the file does (mitcad#2704: the planes the import makes to carry sketches
  are hidden); the components whose Sketches folder the file hides have it
  hidden in the saved design (at least SKETCH_FOLDERS_HIDDEN_AT_LEAST,
  mitcad#2966);
- placements: each solid of the STEP file has a body of the import of its
  volume (within 1 %) whose centre of mass lies within TOLERANCE of the
  solid's: the occurrences are where the file places them. The solids
  without one are counted (at most MISPLACED_AT_MOST, the state the fix
  left), the farthest named with their components and distances;
- fallbacks: the items of all documents that fall back to the file's
  bodies, each document counted once, at most FALLBACKS_AT_MOST;
- joints (mitcad#2530): the top design's joints that do not come in as
  joints (kept as as-built joints or left out) are counted (at most
  TOP_NOT_JOINTS_AT_MOST), and the joints that come in as joints over the
  design and its documents (each once, at least JOINTS_AT_LEAST), and the
  joints that fail on recompute because neither side can move (the
  timeline the import prints; at most STILL_JOINTS_AT_MOST, mitcad#2706);
- occurrence paths (mitcad#2705): no feature of the saved design fails
  as an occurrence path of its leads through another component than the
  occurrence before it places (at most PATH_FAILURES_AT_MOST): the joints
  into an occurrence that the import gave a copy of its component name
  the copy's occurrences;
- the import's time per document, printed for the record;
- the progress total (mitcad#2635): the items mitcad-cli import-f3d
  --count-items counts before the import (the application's progress
  dialog counts against it) equal the items the import replayed, the top
  design's and each document's once (from the report), in as many
  designs, and go past the largest design's count.

With --compare-serial the package is imported again with one thread (its
documents one after another; the first import has four, its documents
side by side, mitcad#2449) and the two must give the same design:
components, occurrences and their placements, features with their ids,
names and light bulbs, and every document's outcome; both times printed.

With --diagnose the solids, fallbacks and findings are listed in full (for
the package's journal), else the first 20 of each. Skipped when the folder
or the files are not there.

With --from-run the package is not imported again: the counts are made from
an import that was run already, with the same options, its trace on, as the
import lab runs it (mitcad#2848): the folder's run.mitcad, run.json and
run.out (the saved design, the report and the output). With
--reference-bodies the STEP file is not imported either: its placed bodies
come from the `reference.mitcad.bodies.json` an earlier run of this script
kept beside its STEP import (the STEP file does not change).

  python3 f3d-reported-package-test.py --cli <mitcad-cli> --work <folder>
          [--compare-serial] [--diagnose] [--from-run <folder>]
          [--reference-bodies <file>]
"""

import argparse
import hashlib
import json
import math
import os
import re
import subprocess
import sys
import time

PACKAGE = "07f2d948"  # the .f3z package
STEP = "dd03690d"  # its STEP export
SKIP = "f3d reported package: skipped"
TOLERANCE = 0.1  # mm, a body's centre of mass from the STEP solid's
VOLUME = 0.01  # relative volume difference of a body taken for a solid
# The state the import reached (mitcad#2449), recorded, not asserted
# (mitcad#2738): each count is printed beside it, and one past it as a
# finding; update them with the package's journal as the import improves.
# (25.11.2026: 889 of 3534 solids placed; the solids of the three
# assemblies of the older reference layout and of the printed circuit
# boards' inner levels are not, mitcad#2449's notes. 26.11.2026: 1473
# placed, every solid has a body of its volume: the assemblies of the older
# layout come in with their documents, mitcad#2492. The documents they
# bring are imported now, with their own decoder gaps: 42 fallbacks,
# mitcad#2493. 26.11.2026, measured in the check of mitcad#2492's placement
# fixes, mitcad#2528: 2948 placed; the 586 left are under the electronics
# stack's board (224), the blade assembly's line sensors (224), the lift
# system's bearings (64), the geared motors' planetary gears (34), the two
# wheel assemblies (20), one board's swapped package bodies (18) and two
# connectors (2). 26.11.2026, measured in the check of mitcad#2528 and
# mitcad#2530 (dev 8893f3948): 3490 placed, every solid with a body of its
# volume; the 44 left are under the two wheel assemblies (20), one board's
# swapped package bodies (18), the geared motors' planetary gears (4) and
# two connectors (2). mitcad#2556 links the board's history blobs to their
# own components (the swapped bodies): 26 expected. 27.11.2026, measured in
# the check of bundle-dev-180 (with mitcad#2556; recounted from its saved
# report and bodies, mitcad#2597): 26, 3508 placed; the two wheel
# assemblies (20), the geared motors' sun gears (2) and input gears (2) and
# two connectors (2). mitcad#2597 places the levels the other documents'
# own positions move off their stored places (the wheels' tyres and
# bearings now 6.000 mm above the STEP export with the rest of the axle
# groups, where the file itself stores them). Placing the grounded levels
# the top design's paths put elsewhere (the sun gears, the wheels' hubs)
# gave 24 in the bundle-dev-181 and -183 checks but broke two joints of
# the wheel assembly document (93 joints) and was taken back: 26 expected,
# the wheel assemblies (20), the sun gears (2), the input gears (2) and the
# connectors (2). mitcad#2731's traced run, the grounded levels placed
# before the replay with the copied joints on them left out: 24, the sun
# gears placed, but the wheels' parts 25 to 116 mm off and 93 joints. The
# grounded levels now move after the timeline (95 joints expected), and a
# path to a level the design's own captured position put elsewhere places
# it after the timeline: the input gears, which the planetary assembly's
# Position3 put 13 mm off the motor's axis, on it. 22 expected (the wheel
# assemblies 20, the connectors 2); the limit stays at the measured 24
# until a check measures it. Measured in the import lab on dev 199398ccd7
# (mitcad#2848, 1.12.2026, four threads, with --from-run): 24, the input
# gears and sun gears placed, but the front motor part 129.9 mm and the
# blade's three parts 2.7 to 11.6 mm off, as joints of the top design were
# left out (below). The connectors' body is read as a solid now (four
# embedded double-sided faces left out); the paths that end where the wheel
# assembly stores itself place it (the larger group carried the wheel's
# spin on its axle and turned the whole assembly 16.5 mm about it); a path
# that ends at the occurrence's own stored transform does not place its
# level (the second side assembly): 16, the axle groups of the two wheel
# assemblies, each 6.000 mm above the STEP export, the file's own
# placement (mitcad#2597). With mitcad#3003's captured positions of joints'
# values 20 (2.12.2026, import lab): the geared motors' gearbox lid, shell
# and bearing 58.52 mm off and a gear 3.43 mm off, as a geared motor's
# captured position recorded its motor group 58.52 mm along the motor's
# axis; with its occurrences' own placements winning (mitcad#3057, import
# lab, four threads, with --from-run): 14, the two axle groups, 7 solids
# each, 6.000 mm.)
MISPLACED_AT_MOST = 14
# Without mitcad#2492's documents: 33 before mitcad#2493's decoder fixes,
# 16 in its first run (the board holes' flat bottoms and the derive of one
# body at two placements were fixed after it). With both, measured in the
# check of mitcad#2528 and at dev 129c2edb8 (mitcad#2529): 11, the same
# with four threads and with one: the base's rectangular pattern (a
# chamfer wider than its face), path pattern (its
# copies off the plane the state is symmetric about), mirror and Fillet8
# (time), a gear ring's third extrusion, a two-face delete, a one-face
# offset, a derived context, an electronics board item, a component
# mirror (no such feature) and a circular pattern of faces whose openings
# are not planar. The same branch reads the path pattern of a pattern
# (its features once at each copy), the mirror of a cut up to a face (as
# it is) and the derive at two placements (its last operation): 8
# expected. Measured at dev 8893f3948 (mitcad#2556) and in the check that
# brought them in (mitcad#2557): 10, the base's path pattern, mirror,
# rectangular pattern and Fillet8, a gear ring's third extrusion, a
# two-face delete, a one-face offset, an electronics board item, a
# component mirror and a circular pattern of faces (the derived context
# read). The gear ring's extrusion is read since the sketch regions take
# the designs' resolution (mitcad#2557): 9 expected, to be lowered to the
# bundle's run. Measured in the package reports of the bundle-dev-179 and
# -180 checks (dev with mitcad#2557 and mitcad#2573, mitcad#2599): 8, the
# same with four threads and with
# one: the base's rectangular pattern (its chamfer), path pattern, mirror
# and Fillet8, a two-face delete, an electronics board item, a component
# mirror and a circular pattern of faces. The gear ring's third extrusion
# and the one-face offset read. The two-face delete reads since port patch
# 2715 (mitcad#2715: on the file's own state it builds the file's result):
# 7 expected. Measured in the import lab on dev with occt-hold-1
# (mitcad#2832, 30.11.2026, four threads): 5, the base's rectangular
# pattern of a pattern (its inner-element candidate finds no copy of the
# cut it repeats on a body, and on the file's own state its time ran out
# before that candidate; mitcad#2846) and mirror, an electronics
# board item, a component mirror and a circular pattern of faces. The
# base's Fillet8 (mitcad#2713) and Chamfer3 at once (mitcad#2714), the
# two-face delete (mitcad#2715), the one-face offset (mitcad#2716) and the
# base's path pattern read. Measured in the import lab (mitcad#2848,
# 1.12.2026): 4, the base's Mirror4, the electronics board item, the
# component mirror and the circular pattern of faces (the base's
# rectangular pattern reads since mitcad#2846). mitcad#3002 (the import lab, dev2, each document imported
# alone, 1.12.2026): the base's mirror of a cut that changed nothing reads
# (its held-tool candidates no longer ask MitCad's mirror of features to
# join), the circular pattern of a notch's walls reads (the body's faces
# beside openings that lie in no plane close them), the electronics board
# reads as its board's extrusion and the component mirror as a derive, a
# mirror and the copies taken out in its new component: 0 expected (the
# narrow tests cli.f3d_reported_package_<case>, f3d-reported-package-items-test.py).
FALLBACKS_AT_MOST = 0
# Sketches whose light bulb the decoder does not read (sketch class 12).
UNKNOWN_BULBS_AT_MOST = 0
# Construction features whose light bulb the decoder does not read: 11
# before mitcad#2704, all the package's construction planes (plane class
# 0, laid out without the newer class's flag before the name).
UNKNOWN_CONSTRUCTION_BULBS_AT_MOST = 0
# The construction features the design shows (mitcad#2704): the planes
# whose file light bulb is on, one in each of five documents (the bytes of
# the 11 planes read 5 on, 6 off). 42 before: every one of the documents'
# 14 planes in the design (the documents placed twice copy theirs) and the
# 28 fixed planes the import made for copies of the gear sketches.
SHOWN_PLANES_AT_MOST = 5
# The components of the saved design whose Sketches folder is hidden
# (mitcad#2966): the four documents' components whose folder the file
# hides (the base plate's, the gearbox shell's, its lid's and one internal
# gear's), each copied wherever it is placed. 0 before: their sketches with
# the light bulb on (5, 1, 1 and none; each placed twice) were shown.
SKETCH_FOLDERS_HIDDEN_AT_LEAST = 4
# The same of the Construction folders: seven documents' components hide
# theirs (each holding planes), and of the Bodies folders: none.
CONSTRUCTION_FOLDERS_HIDDEN_AT_LEAST = 7
BODY_FOLDERS_HIDDEN_AT_LEAST = 0
# The occurrences inside components of other documents that the top
# design hides (mitcad#2966): 96 in the import lab (test pads, jumpers and
# connectors of the electronics boards, the second stage of both planetary
# gearboxes, parts of a sensor and of the shell), none not found. 0 before:
# those paths were left to the other documents' files.
HIDDEN_INSIDE_AT_LEAST = 96
# The top design's joints that do not come in as joints (kept as as-built
# joints or left out). 31 before mitcad#2530, all kept as as-built joints:
# none of its joints (class version 5) had its sides read. With them read,
# 28 hold exactly at the placements the import gives the occurrences (the
# importer's relation worked out on the saved design of the bundle check
# before the fix); the other three: two whose side one is inside the wheel
# assemblies, whose inner occurrences are 6 to 75 mm from the STEP
# export's (mitcad#2528), and one on a part of a circuit board named by its
# text key, which the decoder dropped from the path before. Measured at dev
# 8893f3948 (mitcad#2556): 1, Assemble5, whose side one is a part of the
# first wheel assembly's second side assembly, which the position the top
# design's paths give it puts at the design's origin (136.6 mm from side
# two); Assemble6 and Assemble52 come in as joints. The same in the check
# of bundle-dev-180, -181 and -183 (mitcad#2597). The design's path to that
# side part puts it where the STEP export has it, but the side part is
# grounded in its own document and stays where its side assembly puts it:
# the top design stores no path to it, and its path to the second side
# assembly ends at the top occurrence's stored transform (mitcad#2731's
# traced run). Measured in the import lab on dev 199398ccd7 (mitcad#2848):
# 18, Assemble5 kept as an as-built joint where the wheel assembly was
# before Position4 and 16 later joints left out as each moved the wheel
# assembly 105.8 mm back there, Assemble8 kept too. With the wheel
# assembly placed by the paths that end where it stores itself, and the
# second side assembly where its document has it, Assemble5's sides meet
# exactly: 0.
TOP_NOT_JOINTS_AT_MOST = 0
# The joints that come in as joints, the top design's and each document's
# once: 36 before mitcad#2530 (2 of the top design); with the top design's
# 28 more at least, and the joints of the documents whose sides (class
# version 5) or motions (states of class version 4) were not read before.
# Measured at dev 8893f3948 (mitcad#2556): 95 (32 of the top design); the
# same in the check of bundle-dev-180. In the bundle-dev-181 and -183
# checks 93: the wheel assembly document's Assemble5 and Assemble6 kept as
# as-built joints, as the wheel's grounded hub, placed where that
# document's paths put it, carried the wheel's bearings along by the
# wheel's own joints (mitcad#2597; grounded levels are not moved again).
# mitcad#2731's first round placed them so again with the wheel's copied
# joints left out: still 93 (the wheel's second bearing fell back 103 mm
# and Assemble6 moved the wheel). They now move after the timeline, where
# no joint follows them: 95 expected. Measured in the import lab
# (mitcad#2848): 80 on dev 199398ccd7 (the top design's 18 above), 98 with
# mitcad#2848's placements (the top design's joints all come in as joints).
# 99 with mitcad#3003 (the top design's Assemble8 and Assemble9 kept as
# as-built joints, the gearbox lids 58.52 mm off), 101 with mitcad#3057
# (the lids where the geared motor's own placements have them).
JOINTS_AT_LEAST = 101
# The joints that fail on recompute because neither side can move. 8 at
# 0.76.0 and dev b2e5ed15 (mitcad#2706): four as-built joints in each
# planetary gear set, between gears, rings and sun gears the planetary
# assembly grounds and frees again by its ground items; the import read
# every ground item as grounding its occurrence, so both ends were grounded
# and stayed apart where the top design's paths placed one of them.
STILL_JOINTS_AT_MOST = 0
# The joints whose side's occurrence path leads through another component
# than the occurrence before it places (mitcad#2705): 15 before (three
# joints into the copies of a bearing assembly, twelve as-built joints of
# the planetary gear sets), whose paths went through the occurrence given
# a copy of its component into the original's occurrences. The error the
# joint shows then, and the one of the occurrence paths of other features.
PATH_FAILURES_AT_MOST = 0
PATH_ERROR = "on its path is placed in another component"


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


def run(args):
    done = subprocess.run(args, capture_output=True, text=True, encoding="utf-8", errors="replace")
    return done.returncode, done.stdout or "", done.stderr or ""


def placed_bodies(cli, design):
    """Each placed body of a saved design: volume, centre of mass, names."""
    status, out, err = run([cli, "info", design, "--properties", "--json"])
    if status != 0:
        sys.exit(f"FAIL mitcad-cli info {design} failed ({status}):\n{(out + err)[-3000:]}")
    # (The store's line, if any, goes to stderr with --json.)
    data = json.loads(out)
    # Kept beside the design, to look into a failure; the timeline with
    # each feature's status too (path_failures).
    with open(design + ".bodies.json", "w", encoding="utf-8") as f:
        json.dump(data["properties"]["bodies"], f)
    with open(design + ".timeline.json", "w", encoding="utf-8") as f:
        # (The report's timeline: {"marker": n, "features": [...]}.)
        timeline = (data.get("report") or {}).get("timeline") or {}
        json.dump(timeline.get("features") or [] if isinstance(timeline, dict) else timeline, f)
    return data["properties"]["bodies"]


def path_failures(design):
    """The features of a saved design (placed_bodies read it) that fail on
    recompute because an occurrence path of theirs leads through another
    component than the occurrence before it places (mitcad#2705)."""
    with open(design + ".timeline.json", encoding="utf-8") as f:
        timeline = json.load(f)
    out = []
    for item in timeline:
        if not isinstance(item, dict):
            continue
        error = item.get("error") or ""
        if PATH_ERROR in error or (" is placed in " in error and ", not in " in error):
            out.append(f"{item.get('name')} ({item.get('type')}): {error}")
    return out


def references(entries):
    """Every document the design refers to, each once (by its URN), with
    its report entry."""
    seen = {}
    todo = list(entries)
    while todo:
        entry = todo.pop(0)
        seen.setdefault(entry.get("document"), entry)
        todo.extend(entry.get("references", []))
    return seen


def replayed_items(report):
    """The timeline items an import replayed (mitcad#2635) and the designs
    it replayed them in: the top design's and those of each document its
    own import brought in (an entry with its import's time); an entry of a
    document imported before for another reference has no time, and its
    documents are the same as that import's, so they are not followed."""
    items = len(report.get("items", []))
    designs = 1
    todo = list(report.get("references", []))
    while todo:
        entry = todo.pop(0)
        if entry.get("seconds") is None:
            continue
        items += sum((entry.get("items") or {}).values())
        designs += 1
        todo.extend(entry.get("references", []))
    return items, designs


def shown_construction(path):
    """The construction planes, axes and points of a saved design whose
    light bulb is on (no `"visible": false`) and whose component's
    Construction folder is not hidden by its eye (mitcad#2966), as `name
    (component)`."""
    with open(path, encoding="utf-8") as f:
        doc = json.load(f)
    names = {c.get("uid"): c.get("name") for c in doc.get("components", [])}
    folders = (doc.get("display") or {}).get("folders") or {}
    return sorted(f"{f.get('name')} ({names.get(f.get('component'), 'root')})"
                  for f in doc.get("features", [])
                  if f.get("type") in ("construction_plane", "construction_axis",
                                       "construction_point")
                  and f.get("visible", True) is not False
                  and not (folders.get(f.get("component") or "C0") or {}).get("construction"))


def hidden_folders(path, folder):
    """The components of a saved design whose `folder` (`sketches`,
    `bodies`, `construction`) is hidden by its eye (`display.folders`,
    mitcad#2966), by name."""
    with open(path, encoding="utf-8") as f:
        doc = json.load(f)
    names = {c.get("uid"): c.get("name") for c in doc.get("components", [])}
    folders = (doc.get("display") or {}).get("folders") or {}
    return sorted(str(names.get(uid, uid)) for uid, hidden in folders.items()
                  if hidden.get(folder))


def compare_designs(path, reference_path):
    """What differs between two saved designs: components, occurrences
    (with their placements to 1e-6) and features (uid, name, type,
    component, suppression)."""
    with open(path, encoding="utf-8") as f:
        ours = json.load(f)
    with open(reference_path, encoding="utf-8") as f:
        theirs = json.load(f)
    out = []

    def rows(doc, key, fields):
        return [tuple(json.dumps(item.get(k), sort_keys=True) for k in fields)
                for item in doc.get(key, [])]

    for key, fields in (("components", ("uid", "name")),
                        ("features", ("uid", "name", "type", "component", "suppressed",
                                      "visible"))):
        a, b = rows(ours, key, fields), rows(theirs, key, fields)
        if a != b:
            only = [r for r in a if r not in b][:5]
            missing = [r for r in b if r not in a][:5]
            out.append(f"{key}: {len(a)} against {len(b)}; only here {only}; only serial {missing}")
    occurrences = {o["uid"]: o for o in theirs.get("occurrences", [])}
    for o in ours.get("occurrences", []):
        r = occurrences.pop(o["uid"], None)
        if r is None or (o["component"], o["parent"]) != (r["component"], r["parent"]):
            out.append(f"occurrence {o['uid']} differs: {o} / {r}")
            continue
        t = o.get("transform", [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]])
        u = r.get("transform", [[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]])
        if max(abs(t[i][j] - u[i][j]) for i in range(3) for j in range(4)) > 1e-6:
            out.append(f"occurrence {o['uid']} placed otherwise: {t} / {u}")
    out += [f"occurrence {uid} only in the serial import" for uid in occurrences]
    return out


def compare_documents(ours, theirs):
    """What differs between two imports' documents (by URN): status, items
    by outcome, fallbacks, light bulbs, joints."""
    out = []

    def fallen(d):
        # The items only: why an item fell back may differ where its time
        # ran out (the item's time limit on a loaded machine), in either
        # import.
        return [f.split(":")[0] for f in d.get("fallbacks") or []]

    for urn in sorted(set(ours) | set(theirs)):
        a, b = ours.get(urn) or {}, theirs.get(urn) or {}
        for key in ("status", "items", "light_bulbs", "joints"):
            if a.get(key) != b.get(key):
                out.append(f"{a.get('name') or b.get('name')}: {key} {a.get(key)} / {b.get(key)}")
        if fallen(a) != fallen(b):
            out.append(f"{a.get('name') or b.get('name')}: fallbacks {fallen(a)} / {fallen(b)}")
    return out


def turned(turn, v):
    return [sum(turn[i][k] * v[k] for k in range(3)) for i in range(3)]


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--diagnose", action="store_true")
    parser.add_argument("--compare-serial", action="store_true")
    parser.add_argument("--from-run")
    parser.add_argument("--reference-bodies")
    options = parser.parse_args()
    root = folder()
    if not root or not os.path.isdir(root):
        print(f"{SKIP} (MITCAD_F3D_REPORTED is not set and no f3d-reported folder is beside "
              f"MITCAD_F3D_CORPUS)")
        return 0
    package = find(root, ".f3z", PACKAGE)
    step = find(root, ".step", STEP) or find(root, ".stp", STEP)
    if package is None or step is None:
        print(f"{SKIP} (no package {PACKAGE} or STEP file {STEP} under {root})")
        return 0
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    # What differs from the state recorded, reported at the end; nothing
    # here fails the run (mitcad#2738).
    findings = []

    def finding(what, items=None):
        if items is None:
            findings.append(what)
        elif items:
            shown = items if options.diagnose else items[:20]
            more = len(items) - len(shown)
            findings.append(f"{what}: {len(items)}:\n    " + "\n    ".join(shown)
                            + (f"\n    and {more} more" if more else ""))

    # The import, saved with its report (or the one of --from-run).
    if options.from_run:
        given = os.path.abspath(options.from_run)
        saved = os.path.join(given, "run.mitcad")
        report_path = os.path.join(given, "run.json")
        with open(os.path.join(given, "run.out"), encoding="utf-8", errors="replace") as f:
            out, err = f.read(), ""
        status = 0 if os.path.isfile(saved) and os.path.isfile(report_path) else 1
        seconds = 0.0
        print(f"note the import of {given} (not run here)")
    else:
        saved = os.path.join(work, "imported.mitcad")
        report_path = os.path.join(work, "report.json")
        clock = time.monotonic()
        status, out, err = run([options.cli, "import-f3d", package, "--save", saved,
                                "--report", report_path, "--threads", "4", "--hang-limit",
                                "600"])
        seconds = time.monotonic() - clock
    # Its text report and, with MITCAD_IMPORT_TRACE, its trace, kept.
    with open(os.path.join(work, "import-output.txt"), "w", encoding="utf-8") as f:
        f.write(out)
        f.write(err)
    import_text = out + err
    if status != 0:
        print(f"FAIL the import failed ({status}):\n{(out + err)[-4000:]}")
        return 1
    with open(report_path, encoding="utf-8") as f:
        report = json.load(f)["designs"][0]
    counts = {}
    for item in report.get("items", []):
        counts[item.get("outcome")] = counts.get(item.get("outcome"), 0) + 1
    print(f"note the import took {seconds:.0f} s; the top design's items: {counts}")
    documents = references(report.get("references", []))
    linked = [d for d in documents.values() if d.get("status") == "linked" or d.get("items")]
    print(f"note {len(documents)} documents referred to, {len(linked)} imported")
    timed = sorted(((d.get("seconds") or 0.0, d.get("name") or d.get("document"))
                    for d in documents.values()), reverse=True)
    print("note the documents' own imports, the longest first: "
          + ", ".join(f"{name} {s:.1f} s" for s, name in timed[:12]))
    not_linked = [f"{d.get('name') or d.get('document')}: {d.get('status')} {d.get('note') or ''}"
                  for d in documents.values() if d.get("status") not in ("linked", "found")]
    finding("documents not imported", not_linked)

    # The progress dialog's total (mitcad#2635): the items the import
    # replays, counted before it (--count-items, as the application's
    # import process does), equal the items its report has replayed.
    status, out, err = run([options.cli, "import-f3d", package, "--count-items", "--threads", "4"])
    if status != 0:
        finding(f"the item count failed ({status}): {(out + err)[-2000:]}")
    else:
        counted = json.loads(out)
        replayed, imports = replayed_items(report)
        print(f"note the items counted before the import: {counted['items']} in "
              f"{len(counted['designs'])} designs; replayed: {replayed} in {imports} designs")
        if counted["items"] != replayed or len(counted["designs"]) != imports:
            finding(f"the progress total: {counted['items']} items in {len(counted['designs'])} designs "
                 f"counted, {replayed} in {imports} designs replayed")
        largest = max(d["items"] for d in counted["designs"])
        if counted["items"] <= largest:
            finding(f"the progress total {counted['items']} is not past the largest design's "
                 f"{largest} items")

    # Light bulbs.
    unknown = [f"{d.get('name')}: {d['light_bulbs']['sketch_bulbs_unknown']} of "
               f"{d['light_bulbs']['sketch_bulbs']} sketches"
               for d in documents.values()
               if (d.get("light_bulbs") or {}).get("sketch_bulbs_unknown")]
    unknown_sketches = sum((d.get("light_bulbs") or {}).get("sketch_bulbs_unknown", 0)
                           for d in documents.values())
    print(f"note {unknown_sketches} sketches whose light bulb the import did not read, in "
          f"{len(unknown)} documents (recorded: at most {UNKNOWN_BULBS_AT_MOST})")
    if options.diagnose:
        for line in unknown:
            print(f"     {line}")
    if unknown_sketches > UNKNOWN_BULBS_AT_MOST:
        finding(f"sketches whose light bulb the import did not read, more than "
                f"{UNKNOWN_BULBS_AT_MOST}", unknown)
    bulbs = report.get("light_bulbs", {})
    print(f"note light bulbs: {bulbs}")
    if bulbs.get("copies_differ", 0) > 0:
        finding(f"{bulbs['copies_differ']} of {bulbs.get('copied')} sketches and construction "
                f"features copied into components of other documents are shown or hidden "
                f"otherwise than in their documents")
    if not bulbs.get("copied"):
        finding("no sketch or construction feature was copied into a component of another document")
    # Construction planes (mitcad#2704): every document's have the file's
    # light bulb, and the design shows only those the file shows; the
    # planes the import makes to carry sketches are hidden.
    unknown = [f"{d.get('name')}: {d['light_bulbs']['construction_bulbs_unknown']} of "
               f"{d['light_bulbs']['construction_bulbs']} construction features"
               for d in documents.values()
               if (d.get("light_bulbs") or {}).get("construction_bulbs_unknown")]
    unknown_construction = sum((d.get("light_bulbs") or {}).get("construction_bulbs_unknown", 0)
                               for d in documents.values())
    carriers = sum((d.get("light_bulbs") or {}).get("carrier_planes", 0)
                   for d in documents.values()) + bulbs.get("carrier_planes", 0)
    print(f"note {unknown_construction} construction features whose light bulb the import did "
          f"not read; {carriers} planes made to carry sketches")
    if unknown_construction > UNKNOWN_CONSTRUCTION_BULBS_AT_MOST:
        finding(f"construction features whose light bulb the import did not read, more than "
             f"{UNKNOWN_CONSTRUCTION_BULBS_AT_MOST}", unknown)
    shown = shown_construction(saved)
    print(f"note {len(shown)} construction features shown: {', '.join(shown)}")
    if len(shown) > SHOWN_PLANES_AT_MOST:
        finding(f"construction features shown, more than the file's {SHOWN_PLANES_AT_MOST}", shown)
    # Folders (mitcad#2966): those the file hides are hidden in the
    # documents' imports and in their copies in the design.
    for folder, key, at_least in (
            ("Sketches", "sketches", SKETCH_FOLDERS_HIDDEN_AT_LEAST),
            ("Construction", "construction", CONSTRUCTION_FOLDERS_HIDDEN_AT_LEAST),
            ("Bodies", "bodies", BODY_FOLDERS_HIDDEN_AT_LEAST)):
        folders = hidden_folders(saved, key)
        field = {"sketches": "sketch", "bodies": "body"}.get(key, key) + "_folders_hidden"
        in_documents = sum((d.get("light_bulbs") or {}).get(field, 0)
                           for d in documents.values())
        print(f"note {len(folders)} components with their {folder} folder hidden in the "
              f"design ({in_documents} in the documents' imports; recorded: at least "
              f"{at_least}): {', '.join(folders)}")
        if len(folders) < at_least:
            finding(f"components with their {folder} folder hidden, fewer than {at_least}",
                    folders)
    # What the top design hides inside components of other documents
    # (mitcad#2966): every path whose levels the documents have.
    components = report.get("components") or {}
    print(f"note occurrences inside components of other documents hidden as in the file: "
          f"{components.get('hidden_inside_applied', 0)} "
          f"({components.get('hidden_inside_left_out', 0)} not found)")
    if components.get("hidden_inside_applied", 0) < HIDDEN_INSIDE_AT_LEAST:
        finding(f"occurrences inside components of other documents hidden, fewer than "
                f"{HIDDEN_INSIDE_AT_LEAST}")

    # Fallbacks, each document once.
    fallbacks = [f"(top design) {i.get('name')}: {i.get('note')}" for i in report.get("items", [])
                 if i.get("outcome") == "fallback"]
    for d in documents.values():
        fallbacks += [f"{d.get('name')}: {f}" for f in d.get("fallbacks", [])]
    print(f"note {len(fallbacks)} items fall back to the file's bodies (recorded: at most "
          f"{FALLBACKS_AT_MOST})")
    if options.diagnose:
        for line in fallbacks:
            print(f"     {line}")
    if FALLBACKS_AT_MOST is not None and len(fallbacks) > FALLBACKS_AT_MOST:
        finding(f"fallbacks, more than {FALLBACKS_AT_MOST}", fallbacks)

    # Joints (mitcad#2530): the top design's that do not come in as joints,
    # and those that do over the package, each document once.
    joints = report.get("joints", {})
    print(f"note the top design's joints: {joints}")
    for d in documents.values():
        if d.get("joints"):
            print(f"note {d.get('name')}'s joints: {d['joints']}")
    if options.diagnose:
        for item in report.get("items", []):
            note = item.get("note") or ""
            kind = item.get("type") or ""
            if note and ("Joint" in kind or "Snapshot" in kind or "Ground" in kind):
                print(f"     {item.get('index')} {item.get('name')} ({item.get('type')}, "
                      f"{item.get('outcome')}): {note}")
    not_joints = [f"{i.get('name')} ({i.get('outcome')}): {i.get('note')}"
                  for i in report.get("items", [])
                  if i.get("type") == "Joint"
                  and (i.get("outcome") == "skipped"
                       or "kept as an as-built joint" in (i.get("note") or ""))]
    as_joints = joints.get("joints", 0) + sum((d.get("joints") or {}).get("joints", 0)
                                              for d in documents.values())
    print(f"note {len(not_joints)} of the top design's joints do not come in as joints "
          f"(recorded: at most {TOP_NOT_JOINTS_AT_MOST}); {as_joints} joints of the package "
          f"come in as joints (recorded: at least {JOINTS_AT_LEAST})")
    if len(not_joints) > TOP_NOT_JOINTS_AT_MOST:
        finding(f"the top design's joints that do not come in as joints, more than "
                f"{TOP_NOT_JOINTS_AT_MOST}", not_joints)
    if as_joints < JOINTS_AT_LEAST:
        finding(f"{as_joints} joints of the package come in as joints, fewer than "
                f"{JOINTS_AT_LEAST}")

    # The design's joints that fail on recompute (its timeline as the
    # import prints it), and of them those that fail because neither side
    # can move (mitcad#2706).
    if "Timeline (marker" not in import_text:
        finding("the import printed no timeline to read the joints' recompute from")
    failed = [line.strip() for line in import_text.splitlines()
              if re.match(r"^\s+F\d+ .* \((joint|as_built_joint)\): error: ", line)]
    still = [line for line in failed if "neither side can move" in line]
    print(f"note {len(failed)} joints fail on recompute, {len(still)} of them because neither "
          f"side can move")
    if options.diagnose:
        for line in failed:
            print(f"     {line}")
    if len(still) > STILL_JOINTS_AT_MOST:
        finding(f"joints that fail on recompute because neither side can move, more than "
             f"{STILL_JOINTS_AT_MOST}", still)

    # Placements against the STEP file's solids.
    if options.reference_bodies:
        with open(options.reference_bodies, encoding="utf-8") as f:
            theirs = json.load(f)
    else:
        reference = os.path.join(work, "reference.mitcad")
        status, out, err = run([options.cli, "import", step, "--save", reference])
        if status != 0:
            print(f"FAIL the STEP file's import failed ({status}):\n{(out + err)[-4000:]}")
            return 1
        theirs = placed_bodies(options.cli, reference)
    ours = placed_bodies(options.cli, saved)
    # Features whose occurrence paths go through the wrong component
    # (mitcad#2705), as the saved design recomputes.
    wrong_paths = path_failures(saved)
    print(f"note {len(wrong_paths)} features fail as an occurrence path of theirs leads through "
          f"another component")
    if options.diagnose:
        for line in wrong_paths:
            print(f"     {line}")
    if len(wrong_paths) > PATH_FAILURES_AT_MOST:
        finding(f"features whose occurrence paths lead through another component, more than "
             f"{PATH_FAILURES_AT_MOST}", wrong_paths)
    # The design is compared in MitCad's coordinates: a Y-up design came
    # in turned to stand on Z up (mitcad#1937), its STEP export is not.
    upright = report.get("upright") or {}
    turn = upright.get("matrix") if upright.get("turned") else None
    if turn is None:
        turn = [[1, 0, 0], [0, 1, 0], [0, 0, 1]]
    print(f"note {len(theirs)} solids in the STEP file, {len(ours)} placed bodies in the import"
          f"{'; the design turned ' + str(turn) if upright.get('turned') else ''}")

    def name(body):
        return f"{body.get('component_name') or '(root)'}/{body.get('name')} {body.get('path') or ''}"

    misplaced, missing, distances = [], [], []
    # Per top-level occurrence of the STEP file: its solids, those not at
    # their place, its component's name.
    by_top = {}
    for solid in theirs:
        top = (solid.get("path") or "(root)").split("/")[0]
        tally = by_top.setdefault(top, [0, 0, solid.get("component_name")])
        tally[0] += 1
        centre = turned(turn, solid["center_of_mass"])
        volume = solid["volume"]
        best = None
        for body in ours:
            if abs(body["volume"] - volume) > VOLUME * max(abs(volume), 1e-9):
                continue
            d = math.dist(centre, body["center_of_mass"])
            if best is None or d < best[0]:
                best = (d, body)
        if best is None:
            missing.append(f"{name(solid)} ({volume:.1f} mm3)")
            tally[1] += 1
            continue
        distances.append(best[0])
        if best[0] > TOLERANCE:
            misplaced.append((best[0], f"{name(solid)} {best[0]:.3f} mm from {name(best[1])}"))
            tally[1] += 1
    misplaced.sort(reverse=True)
    placed = sum(1 for d in distances if d <= TOLERANCE)
    print(f"note {placed} of {len(theirs)} STEP solids have a body of the import within "
          f"{TOLERANCE} mm; {len(misplaced)} farther, {len(missing)} without a body of their "
          f"volume (recorded: at most {MISPLACED_AT_MOST} not at their place)")
    for top, (n, off, component) in sorted(by_top.items(), key=lambda x: -x[1][1]):
        if off:
            print(f"note   {off} of {n} solids not at their place under {top} (e.g. {component})")
    if options.diagnose or MISPLACED_AT_MOST is None:
        for _, line in misplaced:
            print(f"     misplaced: {line}")
        for line in missing:
            print(f"     no body of its volume: {line}")
    if MISPLACED_AT_MOST is not None and len(misplaced) + len(missing) > MISPLACED_AT_MOST:
        finding(f"STEP solids without a body of the import at their place, more than "
                f"{MISPLACED_AT_MOST}", [line for _, line in misplaced] + missing)

    # The serial import as the reference (mitcad#2449): with one thread the
    # documents are imported one after another; with four, side by side.
    # The design, its components, occurrences, features and their ids and
    # names, and every document's outcome must be the same.
    if options.compare_serial:
        serial_work = os.path.join(work, "serial")
        os.makedirs(serial_work, exist_ok=True)
        serial_saved = os.path.join(serial_work, "imported.mitcad")
        serial_report_path = os.path.join(serial_work, "report.json")
        clock = time.monotonic()
        status, out, err = run([options.cli, "import-f3d", package, "--save", serial_saved,
                                "--report", serial_report_path, "--threads", "1",
                                "--hang-limit", "600"])
        serial_seconds = time.monotonic() - clock
        if status != 0:
            finding(f"the serial import failed ({status}): {(out + err)[-2000:]}")
        else:
            print(f"note the serial import took {serial_seconds:.0f} s, the one with four "
                  f"threads {seconds:.0f} s")
            differences = compare_designs(saved, serial_saved)
            with open(serial_report_path, encoding="utf-8") as f:
                serial_report = json.load(f)["designs"][0]
            differences += compare_documents(documents,
                                             references(serial_report.get("references", [])))
            finding("differences from the serial import", differences)

    # The counts for the package's journal, and what differs from the state
    # recorded; the run does not fail on them (mitcad#2738).
    for line in findings:
        print(f"finding {line}")
    print(f"counts  {bulbs.get('copies_differ', 0)} of {bulbs.get('copied')} copies shown or "
          f"hidden otherwise than in their documents; {unknown_sketches} sketches' light bulbs "
          f"unread; {placed} of {len(theirs)} STEP solids placed, "
          f"{len(misplaced) + len(missing)} not (recorded {MISPLACED_AT_MOST}); "
          f"{len(fallbacks)} fallbacks (recorded {FALLBACKS_AT_MOST}); {as_joints} joints as "
          f"joints (recorded {JOINTS_AT_LEAST}), {len(not_joints)} of the top design's not "
          f"(recorded {TOP_NOT_JOINTS_AT_MOST}); {len(findings)} findings")
    return 0


if __name__ == "__main__":
    sys.exit(main())
