# SPDX-License-Identifier: MIT
"""A knurl on a head after a modelled thread on its stud, as in MitCad Cloud
report #2576 (mitcad#7290).

In Component2 a head 40 across and 20 long, its rims chamfered by 2 mm,
stands on a stud 20 across and 30 long. Thread1 (F15, M20x2.5 6g, modelled)
lies on the stud, Knurl1 (F17, crossed with raised points, pitch 1.6) on the
head after it. With the thread 23 mm long, as saved, the knurl was refused
("the material under the face is not whole all round the knurl"); with
22 mm, or with the knurl before the thread, it was made.

The test builds that component itself (`build`), its features with the
report's uids and definitions, so that it runs everywhere. The reporter's own
file (never committed), in `cloud-2576/` under MITCAD_MITCAD_REPORTED and
found by its content id, goes through the same runs where it is stored.

Three runs of each, each on the file the one before saved:

- as saved (23 mm), then the thread 22 mm long;
- that file reopened, the thread 23 mm long again, and Recompute All;
- that file reopened, the same volume as before saving, then the knurl
  moved before the thread.

After every step both features are ok and the body is one valid solid. After
each run the knurl's faces cover the head's side from chamfer to chamfer
(x = 2 to 18, 20 from the axis all round), as many of them each time, and the
thread's faces are on the stud alone; the 22 mm thread reaches 1 mm less far
than the 23 mm one, and the two orders give the same volume.

MITCAD_TRACE_KNURL is set and each knurl's ring check printed: the band, what
the cut took and what the whole body's volumes say of it.

  python3 knurl-after-thread-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import re
import sys

from reported_designs import check, fail, feature, find_design, load, run, timed_run, value

FOLDER = "cloud-2576"
IDS = ("f46e5059", "06788591")  # the design, and the report's archive
NOT_STORED = "the reporter's own file: not there, the built one alone"

BODY = "F14.b0"
THREAD = "F15"
KNURL = "F17"
KNURLED = f"{KNURL}:knurl("
THREADED = f"{THREAD}:thread("
BAND = (2.0, 18.0)  # the head's side between its chamfers, along x
HEAD = 20.0  # its radius, and its length along x
PLACE = 1e-2  # mm, of the faces' boxes
# mm3: the two orders' volumes; a hundredth of one turn of the thread's
# groove (some 60 mm3).
SAME_VOLUME = 0.5
QUERIES = [{"query": "faces", "body": BODY, "geometry": True}, {"query": "bodies", "properties": True}]
# The half section of head and stud, turned about its side along x (c14).
SECTION = {"p1": [0, 0], "p3": [0, 20], "p5": [20, 20], "p7": [20, 10], "p9": [50, 10], "p11": [50, 0]}
SIDES = {"c2": ("p1", "p3"), "c4": ("p3", "p5"), "c6": ("p5", "p7"), "c8": ("p7", "p9"), "c10": ("p9", "p11"),
         "c14": ("p11", "p1")}
REGION = "r{c2[c14,c4],c4[c2,c6],c6[c4,c8],c8[c6,c10],c10[c8,c14],c14[c10,c2]}"
RING = re.compile(r"(band_radius|band_length|touched|left|ring_volume|ring_off|whole_off)=(\S+)")


def made():
    """Both features ok, the body one valid solid."""
    return [{"expect": {"feature": THREAD, "status": "ok"}},
            {"expect": {"feature": KNURL, "status": "ok"}},
            {"expect": {"query": {"query": "check_geometry", "bodies": [BODY], "intersections": False},
                        "result": {"bodies": [{"kind": "solid", "valid": True}]}}}]


def build(cli, work):
    """The report's Component2 built from commands and saved; its path."""
    def add(uid, definition):
        return {"cmd": "add_feature", "uid": uid, "def": definition}

    steps = [
        {"comment": "mitcad#7290: a head and its stud, the stud threaded, then the head knurled."},
        {"cmd": "create_component", "name": "Component2"},
        add("F13", {"type": "sketch", "plane": "xy", "entities":
                    [{"id": p, "type": "point", "at": at, "fixed": True} for p, at in SECTION.items()]
                    + [{"id": c, "type": "line", "start": a, "end": b} for c, (a, b) in SIDES.items()]}),
        add("F14", {"type": "revolve", "profiles": [{"sketch": "F13", "region": REGION}],
                    "axis": {"curve": "c14", "sketch": "F13"}, "extent": {"type": "full"},
                    "operation": "new_body"}),
        add("F18", {"type": "chamfer", "body": BODY,
                    "edges": ["E{F14:side(c4[c2,c6])|F14:side(c6[c4,c8])}",
                              "E{F14:side(c2[c14,c4])|F14:side(c4[c2,c6])}"],
                    "size": {"type": "equal_distance", "distance": "2 mm"}}),
        add(THREAD, {"type": "thread", "faces": [{"body": BODY, "face": "F14:side(c8[c6,c10])"}],
                     "thread": {"designation": "M20x2.5", "class": "6g"}, "modeled": True,
                     "length": "23 mm", "offset": "0 mm", "radial_clearance": "0.1 mm",
                     "flank_clearance": "0.1 mm", "chamfer": "start", "chamfer_angle": "45 deg",
                     "chamfer_diameter": "16 mm", "ends": "run_out"}),
        add(KNURL, {"type": "knurl", "faces": [{"body": BODY, "face": "F14:side(c4[c2,c6])"}],
                    "form": "crossed_raised", "pitch": "1.6 mm"}),
    ] + made()
    os.makedirs(work, exist_ok=True)
    script = os.path.join(work, "build-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    design = os.path.join(work, "built.mitcad")
    done = timed_run("build", [cli, "run", script, "--save", design])
    if done.returncode != 0:
        fail(f"build: mitcad-cli run failed ({done.returncode}):\n{done.stdout}{done.stderr}")
    return design


def extent(faces, axis):
    faces = [f for f in faces if f.get("bbox")]
    return (min(f["bbox"]["min"][axis] for f in faces), max(f["bbox"]["max"][axis] for f in faces))


def named(faces, start):
    return [f for f in faces if any(n.startswith(start) for n in f.get("names", []))]


def measured(case, answers):
    """The knurl's face count, the thread's extent along x and the body's
    volume, the faces checked to lie where they belong."""
    faces, bodies = answers
    faces = faces.get("faces", faces) if isinstance(faces, dict) else faces
    bodies = bodies.get("bodies", bodies) if isinstance(bodies, dict) else bodies
    knurled = named(faces, KNURLED)
    threaded = named(faces, THREADED)
    check(knurled, f"{case}: no face of the knurl")
    check(threaded, f"{case}: no face of the thread")
    along = extent(knurled, 0)
    check(all(abs(a - b) <= PLACE for a, b in zip(along, BAND)),
          f"{case}: the knurl reaches from x = {along[0]} to {along[1]}, not from {BAND[0]} to {BAND[1]}")
    for axis in (1, 2):
        # (No tooth's top need lie right on the axis: 68 teeth lie 0.092
        # radians apart, which takes 0.02 mm at the most.)
        across = extent(knurled, axis)
        check(abs(across[0] + HEAD) <= 0.05 and abs(across[1] - HEAD) <= 0.05,
              f"{case}: the knurl does not go all round the head: {across}")
    thread = extent(threaded, 0)
    check(thread[0] >= HEAD - PLACE, f"{case}: the thread reaches into the head: {thread}")
    mine = [b for b in bodies if b.get("uid") == BODY]
    check(len(mine) == 1, f"{case}: {len(mine)} bodies {BODY}")
    volume = float(mine[0]["volume"])
    print(f"ok   {case}: {len(knurled)} faces of the knurl from x = {along[0]:.4f} to {along[1]:.4f}, "
          f"the thread from {thread[0]:.4f} to {thread[1]:.4f}, {volume:.4f} mm3")
    return len(knurled), thread, volume


def print_rings(case, said):
    """The ring checks of a run's knurls (docs/performance.md, `knurl trace`)."""
    rings = [dict(RING.findall(line)) for line in "".join(said).splitlines() if line.startswith("knurl trace:")]
    check(rings, f"{case}: no knurl trace")
    for ring in rings:
        print(f"  {case}: " + ", ".join(f"{k} {v}" for k, v in ring.items()))


def check_design(cli, work, which, design):
    """The three runs on `design`, their cases and files named after `which`."""
    stored = load(design)
    thread = feature(stored, "Thread1")
    knurl = feature(stored, "Knurl1")
    uids = [f["uid"] for f in stored["features"]]
    check(thread["uid"] == THREAD and knurl["uid"] == KNURL and uids.index(THREAD) < uids.index(KNURL),
          f"{which}: Thread1 and Knurl1 are not the report's, the thread first")
    length = thread["length"]
    check(thread["modeled"] and abs(value(stored, length) - 23.0) < 1e-9,
          f"{which}: Thread1 is not modelled 23 mm long")

    def ran(case, source, steps, saved=None):
        said = []
        case = f"{which}-{case}"
        _, answers = run(cli, work, case, source, steps, query=QUERIES, save=saved,
                         env={"MITCAD_TRACE_KNURL": "1"}, said=said)
        print_rings(case, said)
        return measured(case, answers)

    def long(expression):
        return [{"cmd": "set_parameter", "name": length, "expression": expression}] + made()

    shorter = os.path.join(work, f"{which}-shorter.mitcad")
    back = os.path.join(work, f"{which}-back.mitcad")
    # As saved, then 22 mm.
    count22, thread22, _ = ran("22-mm", design, made() + long("22 mm"), shorter)
    # Reopened, 23 mm again, everything computed anew.
    count23, thread23, volume23 = ran(
        "23-mm-again", shorter, made() + long("23 mm") + [{"cmd": "recompute", "all": True}] + made(), back)
    # Reopened as it was saved, then the knurl before the thread.
    count_first, thread_first, volume_first = ran(
        "knurl-first", back,
        made() + [{"expect": {"body": BODY, "volume": volume23}},
                  {"cmd": "reorder_feature", "uid": KNURL, "index": uids.index(THREAD)}] + made())

    check(count22 == count23 == count_first,
          f"{which}: the knurl has {count22}, {count23} and {count_first} faces, not as many each time")
    shorter_by = (thread23[1] - thread23[0]) - (thread22[1] - thread22[0])
    check(0.5 < shorter_by < 1.5, f"{which}: the 22 mm thread is {shorter_by} mm shorter than the 23 mm one")
    check(all(abs(a - b) <= 5 * PLACE for a, b in zip(thread23, thread_first)),
          f"{which}: the thread lies at {thread23} before the knurl and at {thread_first} after it")
    check(abs(volume23 - volume_first) <= SAME_VOLUME,
          f"{which}: {volume23} mm3 with the thread first, {volume_first} mm3 with the knurl first")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    check_design(options.cli, work, "built", build(options.cli, work))
    reported = find_design(work, FOLDER, NOT_STORED, ids=IDS)
    if reported is not None:
        check_design(options.cli, work, "reported", reported)
    print("knurl after thread reported: all checks passed")
    return 0


if __name__ == "__main__":
    sys.exit(main())
