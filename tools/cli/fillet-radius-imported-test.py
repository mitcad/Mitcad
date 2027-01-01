# SPDX-License-Identifier: MIT
"""Fillet Radius on an imported solid (mitcad#8202), with the real kernel,
through `mitcad-cli mcp`.

A block of 40 x 30 x 20 mm whose upright edge between its front and its right
side is rounded 6 goes to a STEP file and comes back as a base feature, a body
without a Fillet to edit. Its faces are found by their geometry, for the import
names them by number. Checked, each radius read back with the Measure query
and the volume worked out by hand:

- the rounding from 6 to 3 and to 9, the faces beside it in their planes;
- the left side moved by a parameter before it: the radius holds;
- undo and redo; saved and reopened: the same body, and the reopened design's
  rounding still takes a new radius.

    python3 fillet-radius-imported-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import math
import os

from wing_mcp import Design, Session, check


def near(value, expected, what, within=1e-6):
    check(isinstance(value, (int, float)) and abs(value - expected) <= within,
          f"{what}: {value}, not {expected}")


class Part(Design):
    """The design with the one body, whose rounding is read back."""

    body = None

    def faces(self):
        return self.listed({"query": "faces", "body": self.body, "geometry": True}, "faces")

    def face(self, what, surface, normal=None):
        """The name of the one face of this surface type and direction."""
        found = [f for f in self.faces() if f["surface"] == surface and
                 (normal is None or all(abs(a - b) <= 1e-6 for a, b in zip(f["normal"], normal)))]
        check(len(found) == 1, f"{len(found)} faces are the {what}: {self.faces()}")
        return found[0]["names"][0]

    def good(self, uid):
        found = self.query({"query": "feature", "uid": uid})
        check(found["status"] == "ok", f"{uid}: {found['status']}, {found.get('error')}")

    def add(self, definition):
        uid = self.command({"cmd": "add_feature", "def": definition})["uid"]
        self.good(uid)
        return uid

    def set_to(self, uid, names, radius):
        self.command({"cmd": "edit_feature", "uid": uid, "def": self.rounded(names, radius)})
        self.good(uid)

    def rounded(self, names, radius):
        return {"type": "rounding_radius", "body": self.body, "faces": [names["rounding"]], "radius": radius}

    def holds(self, names, radius, length, what):
        wall = self.query({"query": "measure", "a": {"body": self.body, "face": names["rounding"]}})
        near(wall["a"]["circle"]["radius"], radius, f"{what}: the radius", 1e-5)
        by_name = {name: f for f in self.faces() for name in f["names"]}
        near(by_name[names["front"]]["origin"][1], 0, f"{what}: the front")
        near(by_name[names["right"]]["origin"][0], 40, f"{what}: the right side")
        whole = self.query({"query": "measure", "a": {"body": self.body}})["a"]["volume"]
        near(whole, (length * 30 - (1 - math.pi / 4) * radius ** 2) * 20, f"{what}: the volume", 1e-3)


def exported(session):
    """The block as a STEP file, written from a design of its own."""
    block = Design(session)
    block.command({"cmd": "add_feature", "uid": "F1", "def": {
        "type": "box", "plane": "xy", "corner": [0, 0], "length": 40, "width": 30, "height": 20,
        "operation": "new_body"}})
    block.command({"cmd": "add_feature", "uid": "F2", "def": {
        "type": "fillet", "body": "F1.b0", "edges": ["E{F1:side0|F1:side1}"], "radius": 6}})
    session.tool("model_export", {"document": block.document, "path": "rounded.step", "format": "step",
                                  "overwrite": True})


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    session = Session(args.cli, os.path.abspath(args.work), "mitcad-fillet-radius-test")
    exported(session)

    part = Part(session)
    brought = session.tool("model_import", {"document": part.document, "path": "rounded.step",
                                            "wrap": False})["result"]
    check(len(brought["bodies"]) == 1, f"imported: {brought}")
    part.body = brought["bodies"][0]["uid"]
    names = {"rounding": part.face("rounding", "cylinder"),
             "front": part.face("front", "plane", [0, -1, 0]),
             "right": part.face("right side", "plane", [1, 0, 0]),
             "left": part.face("left side", "plane", [-1, 0, 0])}
    part.holds(names, 6, 40, "imported")

    # A change before the rounding: the left side 1 further out.
    part.command({"cmd": "add_parameter", "name": "wider", "unit": "mm", "expression": "1 mm"})
    part.add({"type": "offset_face", "body": part.body, "faces": [names["left"]], "distance": "wider"})

    rounding = part.add(part.rounded(names, 3))
    part.holds(names, 3, 41, "set to 3")
    part.set_to(rounding, names, 9)
    part.holds(names, 9, 41, "set to 9")
    part.undo()
    part.holds(names, 3, 41, "undone")
    part.command({"cmd": "redo"})
    part.holds(names, 9, 41, "redone")
    part.command({"cmd": "set_parameter", "name": "wider", "expression": "3 mm"})
    part.good(rounding)
    part.holds(names, 9, 43, "changed before it")

    session.tool("document_save", {"document": part.document, "path": "rounded.mitcad", "overwrite": True})
    again = Part(session, session.tool("document_open", {"path": "rounded.mitcad"})["document"])
    again.body = part.body
    again.holds(names, 9, 43, "reopened")
    again.set_to(rounding, names, 3)
    again.holds(names, 3, 43, "edited after reopening")
    session.close()
    print("ok: the radius of an imported solid's rounding set")


if __name__ == "__main__":
    main()
