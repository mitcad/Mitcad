# SPDX-License-Identifier: MIT
"""A closed-wound extension spring joined with its loops, with the real kernel
(mitcad#8169, W-646): what GitHub #2168 reports, in geometry made here, as the
reported designs are not on every machine (closed-spring-reported-test.py).

The coil is 3.5 turns of radius 12.75 at a pitch of 4.5 mm; at each end a
straight bend goes on along the helix's tangent and a half-circle loop follows,
all of 4.5 mm round wire. The sections lie in planes through the axis, so that
the turns touch and share nothing.

- The coil (Coil, wire of 4.5 mm and, as reported, of 4.499 mm) with bend and
  loop swept on at each end along both their curves, by Join: one valid body of
  the coil's and the loops' material, the second join undone and made again, reopened.
- Five sweeps (loop, bend, helix, bend, loop) united by one Combine: one valid
  body of as much material as they have together; five after undo, one after
  redo, and one in the saved design opened again.
- A tool that does not touch stays a body of its own, said in words.

Faces crossing each other are not asked of check_geometry: turns that touch
along a line all the way are what this spring is made of.

  python3 closed-spring-join-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import math
import os

from reported_designs import check, run, timed_run

RADIUS, PITCH, WIRE, TURNS = 12.75, 4.5, 4.5, 3.5
BEND = 8.0  # how far a bend goes along -Y
LOOP = 8.0  # the loops' radius
SLOPE = PITCH / (2.0 * math.pi * RADIUS)  # the helix's rise by its way round
SECTION = math.pi * WIRE * WIRE / 4.0
SAME = 0.05  # mm3, of some 7000
NOT_TOUCHING = ("A tool body does not touch the target body, so it stays a separate body. Move it onto the "
                "target body to join it, or leave it out of the tools.")


def wound(wire):
    """The coil's volume: its section in a plane through the axis (Pappus)."""
    return math.pi * wire * wire / 4.0 * RADIUS * 2.0 * math.pi * TURNS


class Script:
    """The steps of a design and the ids its features get."""

    def __init__(self):
        self.steps, self.count = [], 0

    def step(self, command):
        self.steps.append(command)
        self.count += 1
        return f"F{self.count}"

    def add(self, definition):
        uid = self.step({"cmd": "add_feature", "def": definition})
        self.steps.append({"expect": {"feature": uid, "status": "ok"}})
        return uid

    def circle(self, plane, x, z):
        """The wire's section on XZ or a plane beside it, whose y is -Z."""
        uid = self.step({"cmd": "sketch.create", "plane": plane})
        self.steps.append({"cmd": "sketch.add_circle", "sketch": uid, "center": [x, -z], "diameter": WIRE})
        return [{"sketch": uid, "region": "r{c1}"}]

    def curves(self, points, curve):
        return self.add({"type": "spatial_sketch", "support": "xy",
                         "points": [{"id": f"p{i + 1}", "at": at} for i, at in enumerate(points)],
                         "curves": [dict(curve, id="c9")]})

    def bend_and_loop(self, side):
        """The two curves on from the helix's start (side -1: the loop hangs
        down) or its end (side 1: it stands up), each a 3D sketch's c9."""
        x, z = -side * RADIUS, 0.0 if side < 0 else TURNS * PITCH
        far = [x, -BEND, z + side * BEND * SLOPE]
        bend = self.curves([[x, 0.0, z], far], {"type": "line", "start": "p1", "end": "p2"})
        # Square to the tangent, away from the coil.
        long = math.hypot(1.0, SLOPE)
        across = [0.0, SLOPE / long, side / long]
        center = [a + LOOP * b for a, b in zip(far, across)]
        end = [a + 2.0 * LOOP * b for a, b in zip(far, across)]
        loop = self.curves([center, far, end], {"type": "arc", "center": "p1", "start": "p2", "end": "p3",
                                                "normal": [-side, 0, 0]})
        return bend, loop, x, z, far

    def sweep(self, profiles, path, operation="new_body"):
        return self.add({"type": "sweep", "profiles": profiles, "path": path, "operation": operation})


def coil_with_loops(wire, loops):
    """The coil and both joins, the second undone and made again; the coil's
    body. `loops`: the material of both bends and loops."""
    s = Script()
    coil = s.add({"type": "coil", "plane": "xy", "center": [0, 0], "diameter": 2.0 * RADIUS,
                  "helix": {"type": "revolutions_and_pitch", "revolutions": TURNS, "pitch": PITCH},
                  "section": "circular", "section_size": wire, "operation": "new_body"})
    for side in (-1, 1):
        bend, loop, x, z, _ = s.bend_and_loop(side)
        s.sweep(s.circle("xz", x, z),
                {"joined": [{"sketch": bend, "curve": "c9"}, {"sketch": loop, "curve": "c9"}]}, "join")
    body = f"{coil}.b0"
    s.steps += [{"cmd": "undo"}, {"expect": {"body": body, "volume": wound(wire) + loops / 2.0, "tolerance": SAME}},
                {"cmd": "redo"}]
    return s.steps, body


def five_sweeps():
    """Loop, bend, helix, bend and loop, each a body of its own."""
    s = Script()
    beside = s.add({"type": "construction_plane", "definition": {"type": "offset", "plane": "xz", "distance": -BEND}})
    helix = s.add({"type": "helix_curve", "axis": "z", "radius": RADIUS, "pitch": PITCH, "revolutions": TURNS})
    ends = []
    for side in (-1, 1):
        bend, loop, x, z, far = s.bend_and_loop(side)
        ends.append([s.sweep(s.circle("xz", x, z), {"spatial_sketch": bend, "curves": ["c9"]}),
                     s.sweep(s.circle(beside, x, far[2]), {"spatial_sketch": loop, "curves": ["c9"]})])
    middle = s.sweep(s.circle("xz", RADIUS, 0.0), {"feature": helix})
    order = [ends[0][1], ends[0][0], middle, ends[1][0], ends[1][1]]
    return s.steps, [f"{uid}.b0" for uid in order]


def make(cli, work, name, steps):
    """The design of a script, saved."""
    script, design = os.path.join(work, f"{name}.json"), os.path.join(work, f"{name}.mitcad")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"W-646: {name}, all synthetic."}] + steps, f, indent=1)
    done = timed_run(name, [cli, "run", script, "--save", design])
    check(done.returncode == 0, f"{name}: mitcad-cli ended with {done.returncode}:\n{done.stdout}{done.stderr}")
    return design


def valid(uids):
    """These bodies and no others, each a valid solid."""
    return [{"expect": {"bodies": len(uids)}},
            {"expect": {"query": {"query": "check_geometry", "bodies": uids, "intersections": False},
                        "result": {"bodies": [{"kind": "solid", "valid": True}] * len(uids)}}}]


def volume(cli, work, case, design, steps, save=None):
    """The volume of the bodies together after `steps`."""
    _, answer = run(cli, work, case, design, steps, query={"query": "bodies", "properties": True}, save=save)
    bodies = answer.get("bodies", answer) if isinstance(answer, dict) else answer
    return sum(body.get("volume", (body.get("properties") or {}).get("volume")) for body in bodies)


def near(what, found, expected, within=SAME):
    print(f"     {what}: {found:.4f} mm3, {expected:.4f} expected")
    check(abs(found - expected) <= within, f"{what}: {found:.4f} mm3, not {expected:.4f}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    cli, work = options.cli, os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    undo, redo = {"cmd": "undo"}, {"cmd": "redo"}

    # Five sweeps, united by one Combine.
    steps, uids = five_sweeps()
    design = make(cli, work, "five", steps)
    apart = volume(cli, work, "apart", design, valid(uids))
    loops = apart - wound(WIRE)
    # A bend's section stays in planes along Y; a loop turns it about its middle.
    near("the bends and loops", loops, 2.0 * SECTION * (BEND + math.pi * LOOP / math.hypot(1.0, SLOPE)), 1.0)

    def join(tools):
        return {"cmd": "add_feature", "def": {"type": "combine", "target": uids[0], "tools": tools,
                                              "operation": "join"}}

    joined, whole = os.path.join(work, "joined.mitcad"), valid(uids[:1])
    one = volume(cli, work, "joined", design,
                 [join(uids[1:])] + whole + [undo, {"expect": {"bodies": 5}}, redo] + whole, save=joined)
    near("the five sweeps joined", one, apart)
    near("the same reopened", volume(cli, work, "joined-reopened", joined, whole), one, 1e-3)
    print("ok   five sweeps joined into one valid body, undone, made again and reopened")

    # A tool that does not touch.
    box = {"cmd": "add_feature", "uid": "F90", "def": {
        "type": "box", "plane": "xy", "corner": [100, 100], "length": 5, "width": 5, "height": 5,
        "operation": "new_body"}}
    _, _, answers = run(cli, work, "disjoint", design, [box, {"preview": join([uids[1], "F90.b0"])}], answers=True)
    said = answers[-1]
    check(said.get("status") == "ok" and said.get("remarks") == [NOT_TOUCHING],
          f"a tool that does not touch: {str(said)[:600]}")
    print("ok   a tool that does not touch stays apart, said in words")

    # The coil with its loops swept on.
    for wire in (WIRE, 4.499):
        steps, body = coil_with_loops(wire, loops)
        name, whole = f"coil-{wire}", valid([body])
        design = make(cli, work, name, steps + whole)
        spring = volume(cli, work, f"{name}-reopened", design, whole)
        near(f"the coil of {wire} mm with its loops, reopened", spring, wound(wire) + loops)
        anew = volume(cli, work, f"{name}-anew", design, [{"cmd": "recompute", "all": True}] + whole)
        near("the same worked out anew", anew, spring, 1e-3)
        print(f"ok   the coil of {wire} mm wire and both loops: one valid body")


if __name__ == "__main__":
    main()
