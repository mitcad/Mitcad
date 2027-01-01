# SPDX-License-Identifier: MIT
# check-all sources: core/model-build/src/trim.rs core/model/src/features/end_trim.rs
"""Members of the reported frame trimmed to one face (mitcad#8196, MitCad
Cloud report #2838; the design never committed), built by the real kernel.

The design: a frame of 80 x 40 mm tubes along the lines of a sketch. The
reporter wants several of them, a brace among them, to end at one existing
face without typing an angle for each.

The test picks by geometry: a flat side of one tube, and five others that
`build_trims` can trim to it, at least one at an oblique angle, with ends on
both sides of the face. Then:

- the preview changes nothing;
- the five are trimmed flush, then 10 mm short: every new end lies in that
  plane, every other end and every other tube stays, and the Cut List has the
  previewed lengths;
- the tube with the face is turned by 180 degrees, which moves the face to
  its other side: the five follow, the gap kept;
- a tube along the face among the five: refused, and nothing changes;
- undone, the frame is as it was; saved and opened again it is as trimmed.

The report's archive is in `cloud-2838/` under MITCAD_MITCAD_REPORTED, found
by its content id (the first 8 hex digits of its SHA-256). Skipped when the
folder or the design is not there.

  python3 build-trim-reported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os
import sys

import test_time_scale
from reported_designs import find_design
from steel_frames import Frame, check, close, fail
from timed_server import TimedServer

FOLDER = "cloud-2838"
ARCHIVE = "0a4175c2"  # the report's archive
SKIP = "build trim reported: skipped"
TIMEOUT = test_time_scale.limit(60)
NEAR = 1e-3  # mm
MEMBERS = 5
GAP = 10.0
OBLIQUE = math.radians(1)


def dot(a, b):
    return sum(x * y for x, y in zip(a, b))


class Reported(Frame):
    """The reported design: what failed in it as saved may fail, no more."""

    failed = None

    def sound(self, what):
        features = self.ask({"query": "timeline"})["features"]
        failed = {f["uid"] for f in features if f["status"] != "ok"}
        if self.failed is not None:
            check(failed <= self.failed, f"{what}: {sorted(failed - self.failed)} fail")
        self.failed = failed if self.failed is None else self.failed


class Tubes:
    """Every profile cut to length: its row and its axis in the design."""

    def __init__(self, frame):
        self.bodies = frame.bodies()
        self.rows = {p["component"]: p for p in frame.ask({"query": "build_parts"})["parts"]
                     if p["role"] == "profile" and p["length"] and p["component"] in self.bodies}

    def axis(self, component):
        """The ends of its axis, A and B, and its direction."""
        rows = self.bodies[component]["transform"]
        way = [rows[i][2] for i in range(3)]
        start = [rows[i][3] for i in range(3)]
        length = self.rows[component]["length"]
        return start, [s + length * w for s, w in zip(start, way)], way

    def same(self, other, components, what):
        for c in components:
            a, b = self.axis(c), other.axis(c)
            check(all(math.dist(p, q) <= NEAR for p, q in zip(a, b)), f"{what}: {c} is at {a}, not {b}")
            va, vb = self.bodies[c]["volume"], other.bodies[c]["volume"]
            close(va, vb, f"{what}: the volume of {c}", 1e-6 * vb)


def sides(frame, tubes, component):
    """The flat faces along a tube."""
    _, _, way = tubes.axis(component)
    return [f for f in frame.faces(tubes.bodies[component], "plane") if abs(dot(f["normal"], way)) < 1e-6]


def likely(tubes, component, face):
    """The tubes whose axis meets the face's plane within half their length
    of an end; none when they are too few, on one side or without a brace."""
    found, braces, on = [], 0, set()
    for other in tubes.rows:
        if other == component:
            continue
        start, end, way = tubes.axis(other)
        lean = dot(way, face["normal"])
        if abs(lean) < 0.02:
            continue
        length = tubes.rows[other]["length"]
        at = dot([o - s for o, s in zip(face["origin"], start)], face["normal"]) / lean
        if not -length / 2 < at < 1.5 * length:
            continue
        found.append(other)
        braces += abs(lean) < math.cos(OBLIQUE)
        stays = start if at > length / 2 else end
        on.add(dot([s - o for s, o in zip(stays, face["origin"])], face["normal"]) > 0)
    return found if len(found) >= MEMBERS and braces and len(on) == 2 else []


def pick(frame, tubes):
    """The common face: its tube, the face, `to`, and the five ends."""
    seen = set()
    for component in sorted(tubes.rows, key=lambda c: int(c[1:])):
        body = tubes.bodies[component]
        for face in sides(frame, tubes, component):
            plane = tuple(round(v, 3) for v in [*face["normal"], dot(face["origin"], face["normal"])])
            if plane in seen:
                continue
            seen.add(plane)
            to = {"occurrence": frame.path(body), "geometry": {"body": body["body"], "face": face["names"][0]}}
            others = [{"component": c} for c in likely(tubes, component, face)]
            if not others:
                continue
            plan = frame.ask({"query": "build_trims", "to": to, "members": others, "gap": 0})
            near = sorted((e for e in plan["ends"] if abs(e["length"] - e["from_length"]) <= e["from_length"] / 2),
                          key=lambda e: abs(e["length"] - e["from_length"]))
            chosen = choose(tubes, face, near)
            if chosen:
                return component, face, to, chosen
    return fail("no side of a tube has five others to trim to it, a brace among them, on both sides")


def side_of(tubes, face, end):
    """Which side of the face the rest of a trimmed tube is on."""
    a, b, _ = tubes.axis(end["component"])
    stays = a if end["end"] == "b" else b
    return math.copysign(1.0, dot([s - o for s, o in zip(stays, face["origin"])], face["normal"]))


def choose(tubes, face, ends):
    """Five of `ends`, the nearest that have a brace and both sides."""
    first = []
    for wanted in (lambda e: e["angle"] > OBLIQUE, lambda e: side_of(tubes, face, e) > 0,
                   lambda e: side_of(tubes, face, e) < 0):
        if any(wanted(e) for e in first):
            continue
        found = next((e for e in ends if wanted(e)), None)
        if found is None:
            return None
        first.append(found)
    chosen = first + [e for e in ends if e not in first]
    return chosen[:MEMBERS] if len(chosen) >= MEMBERS else None


def check_trimmed(frame, before, face, ends, gap, what, moved=()):
    """The ends lie `gap` off the plane through `face`; everything but them
    and `moved` is as `before`."""
    now = Tubes(frame)
    normal = face["normal"]
    trimmed = {e["component"] for e in ends}
    listed = {c: r for r in frame.ask({"query": "build_cut_list"})["rows"] for c in r["components"]}
    for end in ends:
        component = end["component"]
        side = side_of(before, face, end)
        wanted = dot(face["origin"], normal) + side * gap
        planes = [dot(f["origin"], normal) for f in frame.faces(now.bodies[component], "plane")
                  if abs(abs(dot(f["normal"], normal)) - 1) < 1e-8]
        check(any(abs(p - wanted) <= NEAR for p in planes), f"{what}: {component} ends at {planes}, not {wanted}")
        kept = 0 if end["end"] == "b" else 1
        off = math.dist(now.axis(component)[kept], before.axis(component)[kept])
        check(off <= NEAR, f"{what}: the other end of {component} moved by {off} mm")
        row = listed[component]
        length = now.rows[component]["length"]
        if now.rows[component]["ends"][end["end"]] and "turn_angle" in now.rows[component]["ends"][end["end"]]:
            # The rounded corners of the section end short of its box.
            check(0 < row["length"] <= length + NEAR, f"{what}: {row['length']} mm of {component} to saw")
        else:
            close(row["length"], length, f"{what}: {component} in the Cut List", NEAR)
    now.same(before, [c for c in before.rows if c not in trimmed and c not in moved], what)
    return now


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(ARCHIVE,))
    if design is None:
        return 0
    with TimedServer(os.path.abspath(options.cli), work, timeout=TIMEOUT) as server:
        server.part("open")
        frame = Reported(server, os.path.basename(design))
        frame.sound("as saved")
        before = Tubes(frame)
        server.part("pick")
        target, face, to, ends = pick(frame, before)
        members = [{"component": e["component"], "end": e["end"]} for e in ends]
        print(f"a side of {target}, " + ", ".join(
            f"{e['component']} {e['end']} {e['from_length']:.1f} -> {e['length']:.1f} mm at "
            f"{math.degrees(e['angle']):.1f} deg" for e in ends))
        Tubes(frame).same(before, before.rows, "previewed")

        def trim(gap, picked=None):
            return {"cmd": "build_trim", "to": to, "members": picked or members, "gap": gap}

        server.part("trim")
        done = frame.run(trim(0))
        for end, planned in zip(done["ends"], ends):
            close(end["length"], planned["length"], f"{end['component']}: its length as previewed", NEAR)
        check_trimmed(frame, before, face, ends, 0.0, "flush")
        frame.run(trim(GAP))
        short = check_trimmed(frame, before, face, ends, GAP, "with a gap")
        print("ok   five tubes flush with the face, then 10 mm short of it")

        along = [c for c in before.rows if c != target and abs(dot(before.axis(c)[2], face["normal"])) < 1e-9]
        check(along, "no tube runs along the face")
        frame.refused(trim(0, members[:4] + [{"component": along[0]}]), "runs along the profile")
        Tubes(frame).same(short, short.rows, "refused")

        server.part("the face moves")
        frame.run({"cmd": "build_edit", "component": target, "rotate": before.rows[target]["rotate"] + math.pi})
        turned = next(f for f in sides(frame, Tubes(frame), target) if face["names"][0] in f["names"])
        moved = abs(dot([a - b for a, b in zip(turned["origin"], face["origin"])], face["normal"]))
        check(moved > 1, f"the face moved by {moved} mm")
        check_trimmed(frame, before, turned, ends, GAP, "the face moved", moved=(target,))
        print(f"ok   the face moved by {moved:.1f} mm, the five followed; one along it refused")

        server.part("save, open, undo")
        frame.save("trimmed.mitcad")
        opened = Reported(server, "trimmed.mitcad")
        opened.sound("opened")
        check_trimmed(opened, before, turned, ends, GAP, "opened again", moved=(target,))
        for _ in range(3):
            frame.run({"cmd": "undo"})
        Tubes(frame).same(before, before.rows, "undone")
        print("ok   the same opened again, and as reported after three undos")
    return 0


if __name__ == "__main__":
    sys.exit(main())
