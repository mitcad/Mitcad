# SPDX-License-Identifier: MIT
"""Wingtips (mitcad#7196) with the real kernel.

First tests/wing_tips.json (each tip on a constant panel), then on the
ticket's reference wing of three panels, which wing_shapes.py measures from
the airfoils' formulas and docs/wings.md's definitions:

- `types`: one tip after the other in the same wing and back to the first:
  the volumes, the overall span, and the panels and their values untouched;
- `outer_panel`: another chord, sweep and airfoil of the outer panel, which
  the tip follows;
- `downstream`: a box and a parameter that use the tip's extension;
- `exported`: a separate tip alone as STEP and as 3MF, read back closed and
  with its volume;
- `legacy_ends`: the end of a tip without an alignment is where it was;
- `alignments`: on the swept outer panel each alignment of each tip that has
  one, against the line of that share of the chord seen from above;
- `named_fraction`: a fraction with a name edited, kept through other
  airfoils and lengths, on both halves, saved and opened again;
- `arc_alignment`: the same line past an elliptical chord distribution;
- `refused`: tips without an end point, and two answers to one question.

  python3 wing-tips-test.py --cli <mitcad-cli> --work <folder> [--case NAME]
"""

import argparse
import math
import os
import re
import zipfile

from reported_designs import check, timed_run
from wing_mcp import Design, Session
from wing_shapes import (NARROWS, VOLUME, Steps, again, check_near, check_sound, edge_ends, reference_definition,
                         reference_wing, run_cases)

HERE = os.path.dirname(os.path.abspath(__file__))
TIP = "F1.b499000"
# mm of an end point, which the kernel has as a vertex.
PLACE = 1e-5
ALIGNMENTS = [("leading_edge", 0.0), ("quarter_chord", 0.25), ("mid_chord", 0.5), ("trailing_edge", 1.0)]


def script(cli, work):
    """tests/wing_tips.json as it is."""
    done = timed_run("wing_tips.json", [cli, "run", os.path.join(HERE, "tests", "wing_tips.json")], cwd=work)
    check(done.returncode == 0, f"wing_tips.json ({done.returncode}):\n{done.stdout[-3000:]}{done.stderr[-3000:]}")


def types(cli, work):
    """All six on both halves, 1000 mm a side, and the first one again."""
    wing, plain = reference_wing(), reference_definition(symmetry="both")
    tips = [{"type": "raked", "extension": 40, "sweep_angle": "35 deg", "chord_ratio": "60 %"},
            {"type": "flat"}, {"type": "beveled"}, {"type": "rounded"}, {"type": "elliptical", "extension": 45},
            {"type": "pointed", "extension": 60},
            {"type": "raked", "extension": 40, "sweep_angle": "35 deg", "chord_ratio": "60 %"}]
    s = Steps()
    for i, tip in enumerate(tips):
        numbers = dict(tip, **({"chord_ratio": 0.6} if tip["type"] == "raked" else {}))
        volume, reach = 2 * (wing.volume() + wing.tip_volume(numbers)), 1000 + wing.reach(numbers)
        if i == 0:
            s.add(dict(plain, wingtip=tip))
        else:
            s.edit("F1", again(plain, wingtip=tip))
        s.good("F1")
        s.expect(bodies=1)
        s.volume("F1.b0", volume, has_face="F1:upper(p3,m)")
        s.expect(body="F1.b0", min=[None, None, round(-reach, 5)], max=[None, None, round(reach, 5)],
                 tolerance=1e-5)
        if i in (0, 6):
            s.expect(body="F1.b0", **({"keep": "raked"} if i == 0 else
                                      {"volume_kept": "raked", "tolerance": 1e-9}))
        s.query(f"info{i}", "wing_info", uid="F1")
        s.query(f"feature{i}", "feature", uid="F1")
        if i:
            s.sound(f"checked{i}", ["F1.b0"])
    a = s.run(cli, work, "types")
    for i, tip in enumerate(tips):
        info, kind = a[f"info{i}"], tip["type"]
        reach = wing.reach(dict(tip, chord_ratio=0.6))
        check_near(info["half_span"], 1000, 1e-9, f"{kind}: the nominal half span")
        check_near(info["half_span_with_tip"], 1000 + reach, 1e-4, f"{kind}: the half span with the tip")
        check_near(info["wingspan"], 2000 + 2 * reach, 2e-4, f"{kind}: the wingspan")
        check(info["stations"] == a["info0"]["stations"], f"{kind}: other stations than before")
        kept = [{k: v for k, v in a[f"feature{n}"]["def"].items() if k != "wingtip"} for n in (0, i)]
        check(kept[0] == kept[1], f"{kind}: the wing's own definition changed: {kept}")
        if i:
            check_sound(a[f"checked{i}"], 1, f"a {kind} tip")


def outer_panel(cli, work):
    """A tip of its own body while the panel it stands on is changed."""
    s = Steps()
    plain = reference_definition()
    for i, tip in enumerate(({"type": "elliptical"}, {"type": "raked", "sweep_angle": "35 deg"},
                             {"type": "rounded"}, {"type": "pointed", "extension": 50}, {"type": "beveled"})):
        tip = dict(tip, separate_body=True)
        definition = plain if i == 0 else again(plain, center=[600 * i, 0])
        s.add(dict(definition, wingtip=tip))

    def follow(wing):
        for i, tip in enumerate(({"type": "elliptical"}, {"type": "raked"}, {"type": "rounded"},
                                 {"type": "pointed", "extension": 50}, {"type": "beveled"}), 1):
            s.good(f"F{i}")
            s.volume(f"F{i}.b0", wing.volume(), has_face=f"F{i}:end(p3)")
            # The mesh of a rounded or a beveled tip is of many flat faces.
            s.volume(f"F{i}.b499000", wing.tip_volume(tip), 5e-4 if tip["type"] in ("rounded", "beveled") else VOLUME,
                     has_face=f"F{i}:wingtip_base")

    follow(reference_wing())
    s.cmd("set_parameter", name="TipChord", value=120)
    follow(reference_wing(chord=120))
    s.cmd("set_parameter", name="OuterSweep", value="12 deg")
    follow(reference_wing(chord=120, sweep=12))
    # Another airfoil in the first wing alone, by the parameter it has.
    s.cmd("set_parameter", name="TipThick", value=0.14)
    thicker = reference_wing(chord=120, sweep=12, code="0014")
    s.volume("F1.b0", thicker.volume())
    s.volume(TIP, thicker.tip_volume({"type": "elliptical"}))
    s.sound("checked", ["F1.b0", TIP, "F3.b0", "F3.b499000"])
    s.steps[0]["def"]["sections"][2]["profile"]["thickness_ratio"] = "TipThick = 10 %"
    check_sound(s.run(cli, work, "outer-panel")["checked"], 4, "tips on a changed panel")


def downstream(cli, work):
    """The tip's extension is a parameter as any other."""
    wing, s = reference_wing(), Steps()
    s.add(reference_definition(symmetry="both", wingtip={"type": "pointed", "extension": "TipLength = 40 mm"}))
    s.cmd("add_parameter", name="Overall", expression="2 * (1000 mm + TipLength)")
    s.add({"type": "box", "plane": "xy", "corner": [500, 0], "length": "TipLength / 2", "width": 10,
           "height": "Overall / 100", "operation": "new_body"})
    for length in (40, 55):
        if length != 40:
            s.cmd("set_parameter", name="TipLength", value=length)
        for feature in ("F1", "F2"):
            s.good(feature)
        s.expect(parameter="Overall", value=2000 + 2 * length)
        s.expect(body="F2.b0", volume=length / 2 * 10 * (2000 + 2 * length) / 100)
        s.volume("F1.b0", 2 * (wing.volume() + wing.tip_volume({"type": "pointed", "extension": length})))
        s.query(f"info{length}", "wing_info", uid="F1")
    a = s.run(cli, work, "downstream")
    for length in (40, 55):
        check_near(a[f"info{length}"]["wingspan"], 2000 + 2 * length, 1e-6, f"the wingspan with {length} mm")


def read_3mf(path):
    """The one object's mesh: whether every edge is there once each way, and
    the volume inside."""
    with zipfile.ZipFile(path) as z:
        name = next(n for n in z.namelist() if n.lower().endswith(".model"))
        text = z.read(name).decode("utf-8")
    objects = [o for o in re.findall(r"<object\b.*?</object>", text, re.S) if "<triangle " in o]
    check(len(objects) == 1, f"{os.path.basename(path)} has {len(objects)} meshes")

    def rows(tag, names, kind):
        return [tuple(kind(re.search(rf'\b{n}="([^"]*)"', row).group(1)) for n in names)
                for row in re.findall(rf"<{tag}\s[^>]*>", objects[0])]

    points, triangles = rows("vertex", "xyz", float), rows("triangle", ("v1", "v2", "v3"), int)
    edges = {}
    for t in triangles:
        for e in ((t[0], t[1]), (t[1], t[2]), (t[2], t[0])):
            edges[e] = edges.get(e, 0) + 1
    closed = all(n == 1 and edges.get(e[::-1]) == 1 for e, n in edges.items())
    base, volume = points[0], 0.0
    for t in triangles:
        a, b, c = ([v - w for v, w in zip(points[i], base)] for i in t)
        volume += (a[0] * (b[1] * c[2] - b[2] * c[1]) + a[1] * (b[2] * c[0] - b[0] * c[2])
                   + a[2] * (b[0] * c[1] - b[1] * c[0])) / 6
    return closed, volume


def exported(cli, work):
    """The tips of three wings, each written alone."""
    wing, s = reference_wing(), Steps()
    plain = reference_definition()
    tips = [{"type": "rounded"}, {"type": "elliptical", "extension": 45},
            {"type": "raked", "extension": 40, "sweep_angle": "35 deg"}]
    for i, tip in enumerate(tips):
        s.add(dict(plain if i == 0 else again(plain, center=[600 * i, 0]), wingtip=dict(tip, separate_body=True)))
    for i in range(len(tips)):
        for kind in ("step", "3mf"):
            s.told(f"{kind}{i}", "export", path=f"tip{i}.{kind}", bodies=[f"F{i + 1}.b499000"])
    a = s.run(cli, work, "exported")
    s = Steps()
    for i, tip in enumerate(tips):
        for kind in ("step", "3mf"):
            check(a[f"{kind}{i}"]["bodies"] == [f"F{i + 1}.b499000"], f"{kind}: {a[f'{kind}{i}']}")
        s.told(f"read{i}", "import_file", path=f"tip{i}.step", structure="base", wrap=False)
        s.volume(f"F{i + 1}.b0", wing.tip_volume(tip), 5e-4 if tip["type"] == "rounded" else VOLUME)
        s.expect(bodies=i + 1)
    s.sound("checked", [f"F{i + 1}.b0" for i in range(len(tips))])
    check_sound(s.run(cli, work, "exported-read")["checked"], len(tips), "the tips read from STEP")
    for i, tip in enumerate(tips):
        closed, volume = read_3mf(os.path.join(work, f"tip{i}.3mf"))
        check(closed, f"{tip['type']}: the 3MF file's mesh is not closed")
        # A mesh of flat triangles inside a round shape.
        check_near(volume, wing.tip_volume(tip), 0.02 * wing.tip_volume(tip), f"{tip['type']}: the 3MF mesh's volume")


# ---- where a tip ends ----

def tip_edges(feature="F1"):
    """The leading edge, and the end's edge of a raked tip."""
    return (f"E{{{feature}:wingtip_lower|{feature}:wingtip_upper}}", f"E{{{feature}:tip|{feature}:wingtip_upper}}",
            f"E{{{feature}:tip|{feature}:wingtip_lower}}")


def end_of(edges, ratio, raked):
    """The tip's end point, or the place at `ratio` of a raked end's chord."""
    lead, upper, lower = tip_edges()
    nose = edge_ends(edges, lead)[1]
    if not raked:
        return nose
    # The chord ends midway across the trailing edge.
    rear = []
    for name in (upper, lower):
        edge = next(e for e in edges if e["name"] == name)
        rear.append(max((edge["start"], edge["end"]), key=lambda p: math.dist(p, nose)))
    return [n + ratio * ((u + l) / 2 - n) for n, u, l in zip(nose, *rear)]


def legacy_ends(cli, work):
    """Without an alignment the end point is straight outwards from its place
    on the last chord, moved by `offset` and `height`; the definition and
    `wing_info` say nothing of one."""
    wing, s = reference_wing(), Steps()
    plain = reference_definition()
    tips = [({"type": "pointed"}, 0.5, 0, 0, 75), ({"type": "elliptical", "extension": 30}, 0.5, 0, 0, 30),
            ({"type": "pointed", "extension": 50, "termination_ratio": "30 %", "offset": 12, "height": -4},
             0.3, 12, -4, 50)]
    for i, (tip, *_) in enumerate(tips):
        s.add(dict(plain, wingtip=tip)) if i == 0 else s.edit("F1", again(plain, wingtip=tip))
        s.query(f"edges{i}", "edges", body="F1.b0", geometry=True)
        s.query(f"feature{i}", "feature", uid="F1")
        s.query(f"info{i}", "wing_info", uid="F1")
    a = s.run(cli, work, "legacy-ends")
    for i, (tip, ratio, offset, height, long) in enumerate(tips):
        x, y = wing.on_chord(1000.0, ratio)
        for value, wanted, axis in zip(end_of(a[f"edges{i}"], ratio, False), (x + offset, y + height, 1000 + long),
                                       "xyz"):
            check_near(value, wanted, PLACE, f"{tip}: the end's {axis}")
        check("alignment" not in a[f"feature{i}"]["def"]["wingtip"], f"{tip}: {a[f'feature{i}']['def']['wingtip']}")
        check(not a[f"info{i}"].get("tip_alignment"), f"{tip}: {a[f'info{i}'].get('tip_alignment')}")


class Aligned:
    """A tip on the line of one share of the chord, and what is asked of it."""

    def __init__(self, wing, ratio, long, kind, offset=0.0, sweep=0.0):
        self.ratio, self.long, self.kind, self.offset, self.sweep = ratio, long, kind, offset, sweep
        self.wing, (self.start, self.slope) = wing, wing.aligned(ratio)

    def x(self):
        """The aligned point's at the tip's end."""
        if self.kind == "raked":
            # Its sweep comes on top of the line's own angle.
            return self.start + self.long * math.tan(math.atan(self.slope) + math.radians(self.sweep))
        return self.start + self.long * self.slope + self.offset

    def check(self, edges, info, what):
        end = end_of(edges, self.ratio, self.kind == "raked")
        check_near(end[0], self.x(), 0.001, f"{what}: the end's place along the chord")
        check_near(end[2], self.wing.half_span + self.long, PLACE, f"{what}: how far out it ends")
        told = info["tip_alignment"]
        check_near(told["chord_ratio"], self.ratio, 1e-9, f"{what}: the share told")
        for value, wanted, axis in zip(told["end_point"], end, "xyz"):
            check_near(value, wanted, 0.001, f"{what}: the end point told, {axis}")
        # The line itself, through the last panel and on past it.
        inside = [p for p in told["line"] if p[2] <= self.wing.half_span + 1e-9]
        check(len(inside) >= 2 and inside[0][2] <= self.wing.z[-2] + 1e-6, f"{what}: the line {told['line']}")
        for x, _, z in inside:
            check_near(x, self.wing.on_chord(z, self.ratio, len(self.wing.panels) - 1)[0], 1e-6,
                       f"{what}: the line at {z}")
        last = told["line"][-1]
        check_near(last[2], self.wing.half_span + self.long, 1e-6, f"{what}: where the line ends")
        check_near(last[0], self.start + self.long * self.slope, 1e-4, f"{what}: the line's end")


def alignments(cli, work):
    """The outer panel is swept by 25 degrees, narrows from 200 to 150 mm and
    turns by -2 degrees: every share of its chord has a line of its own."""
    wing, s, asked = reference_wing(), Steps(), []
    plain = reference_definition()
    volumes = {"pointed": {"type": "pointed", "extension": 60}, "elliptical": {"type": "elliptical", "extension": 40},
               "raked": {"type": "raked", "extension": 40, "chord_ratio": 0.6}}
    fractions = [*ALIGNMENTS, ("custom", 0.35)]
    for kind, tip in volumes.items():
        for name, ratio in fractions:
            alignment = {"type": name, **({"chord_ratio": f"Align{kind.title()} = 35 %"} if name == "custom" else {})}
            asked.append((f"{kind}, {name}", {**tip, "alignment": alignment},
                          Aligned(wing, ratio, tip["extension"], kind)))
    # What `offset`, `height` and a raked tip's sweep do beside it.
    asked.append(("pointed, moved", {"type": "pointed", "extension": 60, "offset": 7, "height": 3,
                                     "alignment": {"type": "quarter_chord"}},
                  Aligned(wing, 0.25, 60, "pointed", offset=7)))
    for sweep in (15, -10):
        asked.append((f"raked, swept {sweep}", {"type": "raked", "extension": 40, "chord_ratio": 0.6, "sweep_angle":
                                                f"{sweep} deg", "alignment": {"type": "leading_edge"}},
                      Aligned(wing, 0.0, 40, "raked", sweep=sweep)))
    for i, (_, tip, aligned) in enumerate(asked):
        s.add(dict(plain, wingtip=tip)) if i == 0 else s.edit("F1", again(plain, wingtip=tip))
        s.good("F1")
        # Where the end is changes no volume.
        s.volume("F1.b0", wing.volume() + wing.tip_volume(volumes[aligned.kind]))
        s.query(f"edges{i}", "edges", body="F1.b0", geometry=True)
        s.query(f"info{i}", "wing_info", uid="F1")
        s.expect(query={"query": "bodies"}, some={"uid": "F1.b0", "kind": "solid"})
        # The two farthest from the default end, of each kind.
        if aligned.ratio in (0.0, 1.0) and not aligned.sweep:
            s.sound(f"checked{i}", ["F1.b0"])
    a = s.run(cli, work, "alignments")
    for i, (what, _, aligned) in enumerate(asked):
        aligned.check(a[f"edges{i}"], a[f"info{i}"], what)
        check(a[f"info{i}"]["stations"] == a["info0"]["stations"], f"{what}: other stations than before")
        if f"checked{i}" in a:
            check_sound(a[f"checked{i}"], 1, what)


def named_fraction(cli, work):
    """The choice stays while everything it depends on is changed."""
    plain = reference_definition(symmetry="both")
    plain["sections"][2]["profile"]["thickness_ratio"] = "TipThick = 10 %"
    s, asked = Steps(), {}

    def ask(key, wing, ratio, long, sound=False):
        s.good("F1")
        s.expect(parameter="TipAlign", value=ratio)
        s.volume("F1.b0", 2 * (wing.volume() + wing.tip_volume({"type": "pointed", "extension": long})))
        s.query(f"{key} edges", "edges", body="F1.b0", geometry=True)
        s.query(f"{key} info", "wing_info", uid="F1")
        s.expect(query={"query": "bodies"}, some={"uid": "F1.b0", "kind": "solid"})
        if sound:
            s.sound(f"{key} checked", ["F1.b0"])
        asked[key] = Aligned(wing, ratio, long, "pointed")

    def answered(answers):
        for key, aligned in asked.items():
            edges = answers[f"{key} edges"]
            aligned.check(edges, answers[f"{key} info"], key)
            other = edge_ends(edges, "E{F1:wingtip_lower(m)|F1:wingtip_upper(m)}")[1]
            check_near(other[0], aligned.x(), 0.001, f"{key}: the mirrored end's place along the chord")
            check_near(other[2], -1000 - aligned.long, PLACE, f"{key}: how far out the mirrored one ends")
            if f"{key} checked" in answers:
                check_sound(answers[f"{key} checked"], 1, key)
        asked.clear()

    s.add(dict(plain, wingtip={"type": "pointed", "extension": "TipLength = 60 mm",
                               "alignment": {"type": "custom", "chord_ratio": "TipAlign = 30 %"}}))
    ask("a named fraction", reference_wing(), 0.3, 60)
    s.cmd("set_parameter", name="TipAlign", value=0.65)
    ask("another fraction", reference_wing(), 0.65, 60)
    s.cmd("set_parameter", name="TipThick", value=0.14)
    ask("another airfoil", reference_wing(code="0014"), 0.65, 60)
    s.cmd("set_parameter", name="TipLength", value=35)
    ask("another length", reference_wing(code="0014"), 0.65, 35, sound=True)
    s.cmd("set_parameter", name="OuterSweep", value="10 deg")
    ask("another sweep", reference_wing(code="0014", sweep=10), 0.65, 35)
    design = os.path.join(work, "named-fraction.mitcad")
    answered(s.run(cli, work, "named-fraction", save=design))

    s = Steps()
    s.expect(query={"query": "feature", "uid": "F1"},
             result={"def": {"wingtip": {"type": "pointed", "extension": "TipLength",
                                         "alignment": {"type": "custom", "chord_ratio": "TipAlign"}}}})
    ask("opened again", reference_wing(code="0014", sweep=10), 0.65, 35)
    s.cmd("set_parameter", name="TipAlign", value=0.2)
    ask("changed after opening", reference_wing(code="0014", sweep=10), 0.2, 35, sound=True)
    s.undo()
    ask("undone", reference_wing(code="0014", sweep=10), 0.65, 35)
    s.cmd("redo")
    ask("done again", reference_wing(code="0014", sweep=10), 0.2, 35)
    answered(s.run(cli, work, "named-fraction-opened", design=design))


def arc_alignment(cli, work):
    """Past an elliptical chord every line but the sweep's own goes on along
    its tangent at the last station."""
    wing, s, asked = reference_wing(arc=NARROWS), Steps(), []
    plain = reference_definition()
    plain["sections"][2]["chord_distribution"] = {"type": "elliptical"}
    for kind, tip in (("elliptical", {"type": "elliptical", "extension": 40}),
                      ("raked", {"type": "raked", "extension": 40, "chord_ratio": 0.6})):
        for name, ratio in ALIGNMENTS:
            asked.append((f"past an arc, {kind}, {name}", {**tip, "alignment": {"type": name}}, tip,
                          Aligned(wing, ratio, 40, kind)))
    for i, (_, tip, measured, aligned) in enumerate(asked):
        s.add(dict(plain, wingtip=tip)) if i == 0 else s.edit("F1", again(plain, wingtip=tip))
        s.good("F1")
        s.volume("F1.b0", wing.volume() + wing.tip_volume(measured))
        s.query(f"edges{i}", "edges", body="F1.b0", geometry=True)
        s.query(f"info{i}", "wing_info", uid="F1")
        s.expect(query={"query": "bodies"}, some={"uid": "F1.b0", "kind": "solid"})
        if aligned.ratio in (0.25, 1.0):
            s.sound(f"checked{i}", ["F1.b0"])
    a = s.run(cli, work, "arc-alignment")
    for i, (what, _, _, aligned) in enumerate(asked):
        aligned.check(a[f"edges{i}"], a[f"info{i}"], what)
        if f"checked{i}" in a:
            check_sound(a[f"checked{i}"], 1, what)


def refused(cli, work):
    """Tips that have no point to align, and a place told twice: refused, the
    design as it was. The same alignment on a pointed tip is taken."""
    quarter = {"alignment": {"type": "quarter_chord"}}
    tips = [{"type": kind, **quarter} for kind in ("flat", "beveled", "rounded")]
    tips += [{"type": "pointed", "termination_ratio": "40 %", **quarter},
             {"type": "raked", "sweep_angle": "80 deg", **quarter},
             {"type": "elliptical", "alignment": {"type": "custom", "chord_ratio": "130 %"}}]
    session = Session(cli, os.path.join(work, "refused"), "wing-tips-test")
    design = Design(session)
    before = design.state()
    for tip in tips:
        error, content = design.attempt({"cmd": "add_feature", "def": reference_definition(wingtip=tip)})
        check(error, f"{tip} is taken: {str(content)[:1000]}")
        check(design.state() == before, f"{tip} is refused and leaves something behind")
    design.command({"cmd": "add_feature", "def": reference_definition(wingtip={"type": "pointed", **quarter})})
    session.close()


CASES = (script, types, outer_panel, downstream, exported, legacy_ends, alignments, named_fraction, arc_alignment,
         refused)


def main():
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", action="append", help="only this one (more than once: these)")
    run_cases(CASES, parser.parse_args())


if __name__ == "__main__":
    main()
