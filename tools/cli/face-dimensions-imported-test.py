# SPDX-License-Identifier: MIT
"""Linear Dimension and Radial Dimension on an imported solid (mitcad#7919),
with the real kernel, through `mitcad-cli mcp`.

A block of 60 x 40 x 20 mm with a bore of radius 5 through it and a boss of
radius 5, 10 mm high, on it goes to a STEP file and comes back as a base
feature, a body without any sketch to edit. Its faces are found by their
geometry, for the import names them by number. Checked, each size read back
with the Measure query and the volume worked out by hand:

- the top 20 to 24 from the bottom and back, picked either way round;
- the bore's and the boss's radius from 5 to 6;
- the bottom moved by a parameter before them: the sizes hold;
- the front face's top edge 24 to 20 from its bottom edge's midpoint and
  back (mitcad#8107), held while the bottom moves;
- undo and redo; saved and reopened: the same body, and the reopened
  design's dimensions still take a new size.

    python3 face-dimensions-imported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os

from wing_mcp import Design, Session, check

HEIGHT = 20.0


def near(value, expected, what, within=1e-6):
    check(isinstance(value, (int, float)) and abs(value - expected) <= within,
          f"{what}: {value}, not {expected}")


def solid(thickness, bore, boss, boss_height):
    return 60 * 40 * thickness - math.pi * bore ** 2 * thickness + math.pi * boss ** 2 * boss_height


class Part(Design):
    """The design with the one body, whose sizes are read back."""

    body = None

    def add(self, definition):
        uid = self.command({"cmd": "add_feature", "def": definition})["uid"]
        self.good(uid)
        return uid

    def edit(self, uid, definition):
        self.command({"cmd": "edit_feature", "uid": uid, "def": definition})
        self.good(uid)

    def good(self, uid):
        found = self.query({"query": "feature", "uid": uid})
        check(found["status"] == "ok", f"{uid}: {found['status']}, {found.get('error')}")

    def face(self, what, **near_to):
        """The name of the one face whose geometry has these values."""
        faces = self.listed({"query": "faces", "body": self.body, "geometry": True}, "faces")
        found = [f for f in faces if all(
            key in f and all(abs(a - b) <= 1e-6 for a, b in zip(f[key], value) if b is not None)
            for key, value in near_to.items())]
        check(len(found) == 1, f"{len(found)} faces are the {what}: {faces}")
        return found[0]["names"][0]

    def front_edge(self, level):
        """The name of the straight edge along X at Y 0 on this level."""
        edges = self.listed({"query": "edges", "body": self.body, "geometry": True, "curve": "line"}, "edges")
        found = [e for e in edges if all(abs(end[1]) <= 1e-6 and abs(end[2] - level) <= 1e-6
                                         for end in (e["start"], e["end"]))]
        check(len(found) == 1, f"{len(found)} front edges at Z {level}: {edges}")
        return found[0]["name"]

    def sizes(self, faces, gap, bore, boss, volume, what):
        measured = self.query({"query": "measure", "a": {"body": self.body, "face": faces["bottom"]},
                               "b": {"body": self.body, "face": faces["top"]}})
        near(measured["between"]["offset"], gap, f"{what}: the distance")
        for name, radius in (("bore", bore), ("boss", boss)):
            wall = self.query({"query": "measure", "a": {"body": self.body, "face": faces[name]}})
            near(wall["a"]["circle"]["radius"], radius, f"{what}: the {name}'s radius")
        whole = self.query({"query": "measure", "a": {"body": self.body}})["a"]["volume"]
        near(whole, volume, f"{what}: the volume", 1e-3)

    def draft(self, bottom):
        """Draft Analysis pulled against the bottom: the areas per class."""
        answer = self.query({"query": "draft_analysis", "bodies": [self.body], "angle": 1,
                             "pull": {"body": self.body, "face": bottom}, "flip": True, "triangles": False})
        return [answer[f"{name}_area"] for name in ("positive", "under", "negative")]


def exported(session):
    """The block as a STEP file, written from a design of its own."""
    block = Design(session)

    def primitive(kind, level, **sizes):
        plane = {"type": "fixed", "origin": [0, 0, level], "normal": [0, 0, 1], "x_axis": [1, 0, 0]}
        block.command({"cmd": "add_feature", "def": {"type": kind, "plane": plane, **sizes}})

    primitive("box", 0, corner=[0, 0], length=60, width=40, height=HEIGHT, operation="new_body")
    primitive("cylinder", HEIGHT, center=[45, 20], diameter=10, height=10, operation="join")
    primitive("cylinder", 0, center=[15, 20], diameter=10, height=HEIGHT, operation="cut")
    session.tool("model_export", {"document": block.document, "path": "block.step", "format": "step",
                                  "overwrite": True})


def linear(part, fixed, moved, distance):
    return {"type": "linear_dimension", "body": part.body, "fixed": fixed, "moved": moved, "distance": distance}


def between_edges(part, edges, distance):
    return {"type": "linear_dimension", "body": part.body, "fixed_edge": edges[0], "moved_edge": edges[1],
            "distance": distance}


def radial(part, face, radius):
    return {"type": "radial_dimension", "body": part.body, "face": face, "radius": radius}


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    session = Session(args.cli, os.path.abspath(args.work), "mitcad-face-dimensions-test")
    exported(session)

    part = Part(session)
    brought = session.tool("model_import", {"document": part.document, "path": "block.step", "wrap": False})["result"]
    check(len(brought["bodies"]) == 1, f"imported: {brought}")
    part.body = brought["bodies"][0]["uid"]
    faces = {"bottom": part.face("bottom", normal=[0, 0, -1]),
             "top": part.face("top", normal=[0, 0, 1], origin=[None, None, HEIGHT]),
             "bore": part.face("bore", axis=[0, 0, 1], origin=[15, 20, None]),
             "boss": part.face("boss", axis=[0, 0, 1], origin=[45, 20, None])}
    part.sizes(faces, 20, 5, 5, solid(20, 5, 5, 10), "imported")

    # A change before the dimensions: the bottom 1 lower.
    part.command({"cmd": "add_parameter", "name": "lower", "unit": "mm", "expression": "1 mm"})
    part.add({"type": "offset_face", "body": part.body, "faces": [faces["bottom"]], "distance": "lower"})
    part.sizes(faces, 21, 5, 5, solid(21, 5, 5, 10), "the bottom lowered")

    height = part.add(linear(part, faces["bottom"], faces["top"], 24))
    part.sizes(faces, 24, 5, 5, solid(24, 5, 5, 7), "24 high")
    part.edit(height, linear(part, faces["bottom"], faces["top"], 20))
    part.sizes(faces, 20, 5, 5, solid(20, 5, 5, 11), "back to 20")
    part.edit(height, linear(part, faces["top"], faces["bottom"], 24))
    part.sizes(faces, 24, 5, 5, solid(24, 5, 5, 10), "the bottom moved")
    part.edit(height, linear(part, faces["bottom"], faces["top"], 24))

    part.add(radial(part, faces["bore"], 6))
    part.sizes(faces, 24, 6, 5, solid(24, 6, 5, 7), "the bore 6")
    boss = part.add(radial(part, faces["boss"], 6))
    part.sizes(faces, 24, 6, 6, solid(24, 6, 6, 7), "the boss 6")
    part.undo()
    part.sizes(faces, 24, 6, 5, solid(24, 6, 5, 7), "undone")
    part.command({"cmd": "redo"})
    part.sizes(faces, 24, 6, 6, solid(24, 6, 6, 7), "redone")

    # The bottom 3 lower instead: the top follows, 24 above it.
    part.command({"cmd": "set_parameter", "name": "lower", "expression": "3 mm"})
    last = solid(24, 6, 6, 9)
    part.sizes(faces, 24, 6, 6, last, "changed before them")

    # The draft of the edited body, which stays as it is: the top, the boss's
    # top less the bore's mouth, against the walls and the bottom.
    along, under, against = part.draft(faces["bottom"])
    flat = 60 * 40 - math.pi * 36
    near(along, flat, "along the pull", 0.005 * flat)
    near(against, flat, "against the pull", 0.005 * flat)
    walls = 200 * 24 + 12 * math.pi * (24 + 9)
    near(under, walls, "under the angle", 0.005 * walls)
    part.sizes(faces, 24, 6, 6, last, "after the draft analysis")

    # The front face's two long edges, the bottom one's midpoint fixed: the
    # top goes to 20 above it, back and again; 2 higher at the bottom, it
    # follows.
    front = [part.front_edge(-3), part.front_edge(21)]
    gap = part.add(between_edges(part, front, 20))
    last = solid(20, 6, 6, 13)
    part.sizes(faces, 20, 6, 6, last, "the edge 20 from the midpoint")
    part.edit(gap, between_edges(part, front, 24))
    part.sizes(faces, 24, 6, 6, solid(24, 6, 6, 9), "the edge back to 24")
    part.edit(gap, between_edges(part, front, 20))
    part.command({"cmd": "set_parameter", "name": "lower", "expression": "1 mm"})
    part.good(gap)
    part.sizes(faces, 20, 6, 6, solid(20, 6, 6, 11), "the edge after a change before it")
    part.command({"cmd": "set_parameter", "name": "lower", "expression": "3 mm"})

    session.tool("document_save", {"document": part.document, "path": "sizes.mitcad", "overwrite": True})
    again = Part(session, session.tool("document_open", {"path": "sizes.mitcad"})["document"])
    again.body = part.body
    again.sizes(faces, 20, 6, 6, last, "reopened")
    again.edit(boss, radial(again, faces["boss"], 5))
    again.edit(height, linear(again, faces["bottom"], faces["top"], 20))
    again.sizes(faces, 20, 6, 5, solid(20, 6, 5, 13), "edited after reopening")
    again.edit(gap, between_edges(again, front, 24))
    again.sizes(faces, 24, 6, 5, solid(24, 6, 5, 9), "the edge edited after reopening")
    session.close()
    print("ok: sizes set on an imported solid")


if __name__ == "__main__":
    main()
