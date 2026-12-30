# SPDX-License-Identifier: MIT
"""A post's foot fillet that cannot be built, and the design's sizes set in
one command array (mitcad#7909, GitHub #2099), through `mitcad-cli mcp` on the
real kernel.

1. The reported design: a 50 x 50 x 20 mm box, a corner fillet of 3 mm, a
   bottom rim fillet of 2.5 mm, a shell of 1.5 mm and a post of 12 mm joined
   at (8, 8), its foot rounded. Foot fillets of 0.5 and 0.55 mm build, and one
   of 1 mm where the post stands at (8.7, 8.7), is 10 mm wide or the rim fillet
   is 1.5 mm: each adds what was worked out by hand (BUILT below).
2. The foot fillet of 1 mm is refused in words about the face beside its
   edge, stays in the timeline as failed and leaves the body as it was. A
   ping and a query sent behind it are answered after it. The fillet is
   built once: its edges are one chain round the post, the same fillet from
   each, and are not tried one at a time. The tries of the fillet that took
   longest are printed (MITCAD_DRESSUP_TRIES, MITCAD_DRESSUP_TRACE).
3. One size edited and an array of L, W and H rebuild once each, the fillet
   still refused (their times are printed). An array of L, W, H and the foot's
   radius rebuilds once, after the last, and the failed fillet builds: the design made with those
   sizes from the start.
4. A box with a fillet that fails at once: the array of L, W and H rebuilds
   once, each result lists the failure, which is not the command's; a later
   entry reads a result of the array; a refused entry undoes them all.

5. The report's other sizes, refused there: refused as in 2, or built with
   what was worked out by hand (REFUSED below).

Three parts, each a ctest, so that the slow refusals run beside the rest:
`quick` is 1 and 4, `refused` 2 and 3, `sweep` 5.

  python3 mcp-fillet-foot-test.py --cli <mitcad-cli> --work <folder> --part <part>
"""

import argparse
import os
import re
import time

import test_time_scale
import wing_mcp
from wing_mcp import Design, Session, check

# The refused fillet alone took 43 s in the report.
wing_mcp.TIMEOUT = test_time_scale.limit(280)

BODY = "F1.b0"
# The reporter's names of the foot's edges.
REPORTED_EDGES = {"E{F4:offset(F1:bottom)#1|F6:side0}#1", "E{F4:offset(F1:bottom)#1|F6:side0}#0",
                  "E{F4:offset(F1:bottom)#0|F6:side0}"}
# The report's sizes, what they change of the design, and the material (mm3) a
# foot fillet can add there, worked out from the plan's circles and lines (a
# sum over a grid of 0.01 or 0.02 mm, right to about 0.3 %). The post stands
# 0.5 mm from the inner walls, or 1.2 or 1.5 mm where it is moved or thinner:
# - the ring cut off: an open floor's ring, (1 - pi / 4) r^2 round the post,
#   less what the walls and their rim fill already;
# - the ball climbing: a ball of the radius rolled round the foot does not
#   pass between post and wall where the gap is narrower than it is wide, and
#   goes up there to the post's top, 10 mm. With 0.5 mm it touches the wall
#   (its centre 2 mm from the outside) and the post (6.5 mm from the axis)
#   2.5 mm beside the narrowest place, on both sides of it: 2.6 mm2 of gap are
#   closed at each of the two walls, so 52.0 mm3, and 0.6 mm3 are left of the
#   ring. The kernel's own rounding is this one: 52.76 mm3.
BUILT = [("0.5 mm", 0.5, {}, 52.6, 52.6),
         ("0.55 mm", 0.55, {}, 2.14, 59.9),
         ("1 mm, post at 8.7", 1, {"post": 8.7}, 8.24, 135.6),
         ("1 mm, post of 10 mm", 1, {"diameter": 10}, 7.01, 101.4),
         ("1 mm, rim fillet 1.5 mm", 1, {"rim": 1.5}, 8.27, 126.0)]
REFUSED = [("0.6 mm", 0.6, {}, 2.55, 66.9),
           ("0.8 mm", 0.8, {}, 4.60, 94.9),
           ("1.5 mm", 1.5, {}, 16.5, 226.1),
           ("1 mm, post at 8.5", 1, {"post": 8.5}, 8.09, 138.4),
           ("1 mm, post of 11.5 mm", 1, {"diameter": 11.5}, 7.46, 130.5),
           ("1 mm, rim fillet 2 mm", 1, {"rim": 2}, 7.97, 125.1)]
SHOWN_SECONDS = 0.2
SHOWN_LINES = 300


def add(definition):
    return {"cmd": "add_feature", "def": definition}


def box(length, width, height):
    return add({"type": "box", "plane": "xy", "corner": [0, 0], "length": length, "width": width,
                "height": height, "symmetric": False, "operation": "new_body"})


def fillet(edges, radius):
    return add({"type": "fillet", "body": BODY, "edges": edges, "radius": radius})


def volume(design):
    bodies = design.query({"query": "bodies", "properties": True})
    check(len(bodies) == 1, f"one body expected: {bodies}")
    return bodies[0]["volume"]


def parameters(design, values):
    for name, value in values.items():
        design.command({"cmd": "add_parameter", "name": name, "value": value})


def posted_box(session, post=8, diameter=12, rim=2.5, size=(50, 50, 20)):
    """The reported design without its foot fillet, and the foot's edges."""
    design = Design(session)
    if isinstance(size, dict):
        parameters(design, size)
        size = tuple(size)[:3]
    for command in [
            box(*size),
            fillet(["E{F1:side0|F1:side3}"], 3),
            fillet(["E{F1:bottom|F1:side0}"], rim),
            add({"type": "shell", "body": BODY, "faces": ["F1:top"], "inside": 1.5, "outside": 0}),
            add({"type": "construction_plane",
                 "definition": {"type": "offset", "plane": "xy", "distance": 1.5}}),
            add({"type": "cylinder", "plane": "F5", "center": [post, post], "diameter": diameter, "height": 10,
                 "symmetric": False, "operation": "join", "participants": [BODY]})]:
        design.command(command)
    foot = [edge["name"] for edge in design.listed({"query": "edges", "body": BODY}, "edges")
            if "F4:offset(F1:bottom)" in edge["name"] and "F6:side0" in edge["name"]]
    check(foot, "no edge between the post and the floor")
    return design, foot


def foot_fillet(session, words, radius, given, ring, ball, may_fail=False):
    """Rounds the foot of the post of one size. What is wrong, or None."""
    design, foot = posted_box(session, **given)
    before = volume(design)
    began = time.monotonic()
    failed, content = design.attempt(fillet(foot, radius))
    took = time.monotonic() - began
    gained = volume(design) - before
    if failed:
        reason = [entry.get("message", entry["error"]) for entry in content.get("failed_features", [])]
        print(f"foot fillet of {words}: refused in {took:.2f} s: {reason}")
        if not may_fail:
            return f"foot fillet of {words}: {content}"
        kept = design.query({"query": "timeline"})["features"][-1]["uid"] == "F7"
        return None if kept and reason and abs(gained) < 1e-6 else f"foot fillet of {words}: refused, {gained} mm3 added"
    print(f"foot fillet of {words}: built in {took:.2f} s, {gained:.3f} mm3 added (the ring {ring}, the ball {ball})")
    if any(abs(gained - shape) <= 0.01 * shape + 0.25 for shape in (ring, ball)):
        return None
    return f"foot fillet of {words}: {gained} mm3 added, neither the cut ring's {ring} nor the climbing ball's {ball}"


def check_sizes(session, sizes, may_fail):
    faults = [foot_fillet(session, *size, may_fail=may_fail) for size in sizes]
    check(not any(faults), "\n".join(fault for fault in faults if fault))


def print_tries(path, start):
    """The tries of the refused fillet that took longest, as they ended."""
    with open(path, encoding="utf-8", errors="replace") as file:
        file.seek(start)
        lines = file.read().splitlines()
    ended = [line for line in lines if line.startswith("dressup-tries: ")]
    past = [line for line in lines if line.startswith("dressup-trace: ") and "past the narrow faces: try" in line]
    print(f"{len(ended)} tries, {sum(' rounding, ' in line for line in ended)} of them the kernel's roundings; "
          f"{len(past)} lines of tries past the narrow faces")

    def seconds(line):
        return max((float(number) for number in re.findall(r"([0-9]+\.[0-9]+) s\b", line)), default=0.0)

    shown = [line for line in lines if line.startswith(("dressup-tries: ", "dressup-trace: "))
             and seconds(line) >= SHOWN_SECONDS]
    for line in shown[:SHOWN_LINES]:
        print(line[:600])
    if len(shown) > SHOWN_LINES:
        print(f"... and {len(shown) - SHOWN_LINES} more")
    # Each edge alone is the same fillet: tried one at a time after the first,
    # they took 1.7 s of 5.4 s.
    whole = [line for line in ended if re.match(r"dressup-tries: F7 fillet, whole: ", line)]
    check(len(whole) == 1, f"the refused fillet was built {len(whole)} times: {whole}")
    # The box's walls rise from the floor by their rim, which is tangent to it:
    # told before the floor is split under them, which took 4.3 s of 7.0 s.
    check(any("only touches the face's plane" in line for line in past),
          "no wall was told by its rounded side touching the floor's plane only")


def check_refused_then_recovered(session, log):
    sizes = {"L": 50, "W": 50, "H": 20, "R": 1}
    design, foot = posted_box(session, size=sizes)
    check(set(foot) == REPORTED_EDGES, f"the foot's edges are {foot}")
    before = volume(design)
    log_start = os.path.getsize(log)

    # The fillet, and behind it at once a ping and a query.
    first = session.next_id + 1
    began = time.monotonic()
    ask = {"document": design.document}
    for method, params in [
            ("tools/call", {"name": "model_command", "arguments": {**ask, "command": fillet(sorted(foot), "R")}}),
            ("ping", {}),
            ("tools/call", {"name": "model_query", "arguments": {**ask, "query": {"query": "timeline"}}})]:
        session.next_id += 1
        session._send({"jsonrpc": "2.0", "id": session.next_id, "method": method, "params": params})
    answers = [session.answer(first + i) for i in range(3)]
    print(f"foot fillet of 1 mm: refused in {time.monotonic() - began:.2f} s")
    print_tries(log, log_start)

    refused = answers[0]["structuredContent"]
    check(answers[0].get("isError") is True and refused["applied"] is True, f"the foot fillet of 1 mm: {refused}")
    [failed] = refused["failed_features"]
    # (`message` in words, `error` with the names.)
    check(failed["uid"] == "F7" and failed["edited"] and "wider than the face beside its edge" in failed["message"]
          and "is wider than face F4:offset(F1:bottom)" in failed["error"], f"the foot fillet's error: {failed}")
    check("alone" not in failed and "one at a time" not in failed["error"], f"edges tried one at a time: {failed}")
    check(answers[1] == {}, f"the ping behind it: {answers[1]}")
    timeline = answers[2]["structuredContent"]["result"]["features"]
    check([feature["uid"] for feature in timeline][-1] == "F7", f"the timeline behind it: {timeline}")
    check(abs(volume(design) - before) < 1e-6, "the refused fillet changed the body")

    # Edits that leave the fillet failing: one size, then three in an array.
    for sizes in [{"L": 51}, {"L": 52, "W": 51, "H": 21}]:
        began = time.monotonic()
        results = design.session.tool("model_command", {**ask, "command": [
            {"cmd": "set_parameter", "name": name, "value": value} for name, value in sizes.items()]})["results"]
        print(f"{', '.join(sizes)} set, the fillet still refused: {time.monotonic() - began:.2f} s")
        check([result["recomputed"] > 0 for result in results] == [False] * (len(sizes) - 1) + [True],
              f"one rebuild expected, after the last entry: {results}")
        check([entry["uid"] for entry in results[-1]["failed_features"]] == ["F7"], f"the fillet's refusal: {results}")

    sizes = {"L": 60, "W": 55, "H": 25, "R": 0.5}
    began = time.monotonic()
    content = design.session.tool("model_command", {**ask, "command": [
        {"cmd": "set_parameter", "name": name, "value": value} for name, value in sizes.items()]})
    print(f"L, W, H and R in one array: {time.monotonic() - began:.2f} s")
    results = content["results"]
    check([result["changed"] for result in results] == [[name] for name in sizes], f"the entries' changes: {results}")
    check([result["recomputed"] > 0 for result in results] == [False, False, False, True],
          f"one rebuild expected, after the last entry: {results}")
    check(content["failed_features"] == [], f"the fillet still fails: {content['failed_features']}")
    whole, foot = posted_box(session, size=(60, 55, 25))
    whole.command(fillet(foot, 0.5))
    check(abs(volume(design) - volume(whole)) < 1e-6 * volume(whole),
          f"{volume(design)} mm3 with the sizes set in one array, {volume(whole)} mm3 made with them")


def check_arrays(session):
    design = Design(session)
    parameters(design, {"L": 50, "W": 50, "H": 20})
    design.command(box("L", "W", "H"))
    failed, _ = design.attempt(fillet(["E{F1:side0|F1:side3}"], 200))
    check(failed, "a fillet of 200 mm on a box of 50 mm was built")

    def values(*sizes):
        return [{"cmd": "set_parameter", "name": name, "value": value} for name, value in zip("LWH", sizes)]

    # (An answer that is no error: the failure is an earlier command's.)
    named = [{**values(60, 55, 25)[0], "as": "length"}, *values(60, 55, 25)[1:],
             {"cmd": "set_parameter", "name": {"ref": "length.changed.0"}, "comment": "the longest side"}]
    content = design.session.tool("model_command", {"document": design.document, "command": named})
    results = content["results"]
    check([result["recomputed"] > 0 for result in results] == [False, False, True, False],
          f"one rebuild expected, after H: {results}")
    for result in results:
        [entry] = result["failed_features"]
        check(entry["uid"] == "F2" and not entry["edited"], f"the failure of each entry: {result}")
    check(abs(volume(design) - 60 * 55 * 25) < 1e-6, f"the box is {volume(design)} mm3")
    comments = {row["name"]: row["comment"] for row in design.query({"query": "parameters"})
                if row["name"] in ("L", "W", "H")}
    check(comments == {"L": "the longest side", "W": "", "H": ""}, f"the comments: {comments}")

    before = design.state()
    error, content = design.attempt([*values(70, 65, 30), {"cmd": "set_parameter", "name": "Gone", "value": 1}])
    check(error and content["applied"] is False and content["entry"] == 3, f"the refused entry: {content}")
    check(design.state() == before, "a refused array left something behind")
    print("arrays of sizes: one rebuild each, a refused one undone")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", required=True, choices=["quick", "refused", "sweep"])
    options = parser.parse_args()
    if options.part == "refused":
        os.environ["MITCAD_DRESSUP_TRIES"] = "1"
        os.environ["MITCAD_DRESSUP_TRACE"] = "1"
    session = Session(options.cli, options.work, "mcp-fillet-foot-test")
    if options.part == "quick":
        check_arrays(session)
        check_sizes(session, BUILT, may_fail=False)
    elif options.part == "sweep":
        check_sizes(session, REFUSED, may_fail=True)
    else:
        check_refused_then_recovered(session, session.stderr.name)
    session.close()
    print(f"ok: the reported foot fillet, {options.part}")


if __name__ == "__main__":
    main()
