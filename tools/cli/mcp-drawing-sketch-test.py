# SPDX-License-Identifier: MIT
"""A design sketch's command on a drawing sketch, sent as an agent sends it
(mitcad#6233, follow-up of mitcad#5837), on the real kernel.

Through `mitcad-cli mcp` the test builds a plate 40 x 30 x 5, its top view
at 2:1 on Drawing1 and an empty sketch under that view. Then:

- `model_reference` for `sketch.add_line` gives a schema with
  `drawing_sketch` (its three fields) beside `sketch`, one of the two
  given, and an example of that form;
- that example, sent as it is by `model_command`, draws the line in the
  drawing sketch, from (5, 5) to (15, 6) in the sketch's own coordinates,
  as one undo step; the design's timeline stays as it was;
- `sketch.spline` has no such form in its schema, and is refused with it.

  python3 mcp-drawing-sketch-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import os
import sys

import test_time_scale

sys.path.insert(0, os.path.join(os.path.dirname(os.path.abspath(__file__)), "..", "mcp-eval"))

from mcp_client import McpError, Server  # noqa: E402

TIMEOUT = test_time_scale.limit(60)
ADDRESS = {"drawing": "Drawing1", "view": 1, "sketch": 1}
# How near a point lies to where it was drawn, mm.
NEAR = 1e-6


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def schema_of(server, command):
    return server.tool("model_reference", {"command": command})["schema"]


def build(server, document):
    """The plate, its top view on Drawing1 and the view's empty Sketch1."""
    server.command(document, [
        {"cmd": "sketch.create", "as": "sk"},
        {"cmd": "sketch.add_rectangle", "sketch": {"ref": "sk.uid"}, "corner": [0, 0],
         "width": 40, "height": 30},
        {"cmd": "add_feature", "def": {
            "type": "extrude", "profiles": [{"sketch": {"ref": "sk.uid"}, "point": [20, 15]}],
            "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
        {"cmd": "add_drawing", "size": "A3"},
        {"cmd": "add_drawing_view", "drawing": "Drawing1", "type": "base", "direction": "top",
         "at": [150, 150], "scale": "2:1"},
    ])
    added = server.command(document, {"cmd": "add_drawing_sketch", "drawing": "Drawing1",
                                      "view": 1})["result"]
    check(added["sketch"] == 1, f"the view's first sketch: {added}")


def sketch(server, document):
    return server.query(document, {"query": "drawing_sketch", "form": "sketch", **ADDRESS})


def features(server, document):
    return server.query(document, {"query": "document"})["features"]


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True)
    ap.add_argument("--work", required=True)
    args = ap.parse_args()
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)

    with Server(args.cli, work, TIMEOUT) as server:
        document = server.tool("document_create", {})["document"]
        build(server, document)
        before = features(server, document)
        check(sketch(server, document)["entities"] == [], "the new sketch is not empty")

        line = schema_of(server, "sketch.add_line")
        form = line["properties"].get("drawing_sketch", {})
        check(sorted(form.get("required", [])) == ["drawing", "sketch", "view"]
              and sorted(form.get("properties", {})) == ["drawing", "sketch", "view"],
              f"sketch.add_line's drawing_sketch in its schema: {form}")
        check(line.get("oneOf") == [{"required": ["sketch"]}, {"required": ["drawing_sketch"]}]
              and "sketch" not in line["required"],
              f"sketch.add_line's schema does not say that one of the two is given: "
              f"required {line['required']}, oneOf {line.get('oneOf')}")
        examples = [e for e in line["examples"] if "drawing_sketch" in e]
        check(len(examples) == 1 and examples[0]["drawing_sketch"] == ADDRESS,
              f"sketch.add_line's example on a drawing sketch: {line['examples']}")
        print("ok   sketch.add_line's schema has the form on a drawing sketch")

        made = server.command(document, examples[0])["result"]
        check(made.get("drawing_sketch", {}).get("sketch") == 1 and len(made.get("made", [])) == 1,
              f"the example's answer: {made}")
        drawn = sketch(server, document)
        lines = [e for e in drawn["entities"] if e["type"] == "line"]
        check([e["id"] for e in lines] == made["made"], f"the line {made['made']}: {lines}")
        for end, wanted in (("start", [5, 5]), ("end", [15, 6])):
            at = lines[0]["geometry"][end]
            check(all(abs(a - b) <= NEAR for a, b in zip(at, wanted)),
                  f"the line's {end} is at {at}, not at {wanted}")
        check(features(server, document) == before, "the design's timeline changed")
        print("ok   its example draws the line in the drawing sketch")

        undone = server.command(document, {"cmd": "undo"})["result"]
        check(undone["label"] == "Add Line to Sketch1 in view 1 of Drawing1",
              f"the undo step: {undone}")
        check(sketch(server, document)["entities"] == [], "undo left something in the sketch")
        print("ok   one undo step takes it back")

        spline = schema_of(server, "sketch.spline")
        check("drawing_sketch" not in spline["properties"] and "oneOf" not in spline
              and "sketch" in spline["required"],
              f"sketch.spline's schema: {sorted(spline['properties'])}")
        try:
            server.command(document, {"cmd": "sketch.spline", "drawing_sketch": ADDRESS,
                                      "points": [[0, 0], [5, 5], [10, 0]]})
        except McpError as refusal:
            check("does not take" in str(refusal), f"sketch.spline's refusal: {refusal}")
        else:
            check(False, "a drawing sketch took sketch.spline")
        print("ok   sketch.spline has no such form and is refused")
    print("PASS")


if __name__ == "__main__":
    main()
