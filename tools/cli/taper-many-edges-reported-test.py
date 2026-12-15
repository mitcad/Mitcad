# SPDX-License-Identifier: MIT
"""Tapered Extrudes of the reported outlines of GitHub mitcad/Mitcad#811
and #928 (mitcad#2881; never committed), built by the real kernel.

The design is the reporter's `design.mitcad` inside the report's archive in
`github-811/` under MITCAD_MITCAD_REPORTED, found by its content id or by
the archive's, copied into the work folder. Its one sketch (Sketch1, F1, on
XY) holds two outlines of about 300 line segments each, one above the
other, each with ten small holes; nothing else. A widening taper of 1
degree over 100 mm makes walls of each outline meet within the extrusion,
so the taper goes through its resolution (mitcad#1851), whose fuse and its
face merge once ended the process: OCCT's face merge called the
application's copy of a header function that throws on a zero vector
(`tools/occt-own-functions-test.sh`). The Extrude now either builds or
fails with the taper's error in words; the process goes on either way.

The outlines are found by the `profiles` query (the two regions of the
outline set of more than 10000 mm2; the one with exactly 300 segments is
the upper one). The cases, each as the Extrude panel previews it
(`mitcad-cli run --preview`, the application's preview) and as OK adds it
(`add_feature`, the report's headless run), New Body, One Side, Taper
Angle `1 deg`:

- the control: both outlines at 10 mm, two valid solids;
- the ticket's case: the upper outline alone at 100 mm;
- the report's case: both outlines at 100 mm.

A case that builds: the preview and the added feature agree (status and
bodies), each body a solid with the kernel's checker finding nothing
(`check_geometry`), as high as the distance and no narrower than the
profile, wider by at most twice the distance times the taper's tangent;
its volume at least that of the untapered prism. A case that fails: the
preview and the added feature fail alike with the taper's error in words
(`the taper failed ...`, `the taper closes ...`), no kernel class names.
Either way mitcad-cli exits normally; a signal or an abort fails the test.

With --packaged the cli is the packaged one (tools/appimage-test.sh: a
wrapper running `MitCad.AppImage cli`): the control and the ticket's case
only. `--case control|upper|both` (repeatable) runs only those cases: each
is a ctest of its own (cli.taper_many_edges_reported.<case>, mitcad#4858:
the three one after another took over five minutes). Each mitcad-cli run
prints its time, the features that took a second or more and, with the
taper's trace on (MITCAD_TAPER_TRACE), the taper's steps that did
(mitcad#4915: which step of the 100 mm taper takes the time, in every
check's log).

Skipped when the folder or the design is not there.

  python3 taper-many-edges-reported-test.py --cli <mitcad-cli> --work <folder> [--packaged]
                                            [--case control|upper|both]...
"""

import argparse
import json
import math
import os
import sys

from reported_designs import check, fail, find_design, load, timed_run

FOLDER = "github-811"
DESIGN = "d5dafe1d"  # design.mitcad
ARCHIVE = "3ee17c0a"  # the report's archive that holds it
SKIP = "taper many edges reported: skipped"

SKETCH = "F1"
# The cases --case picks: the control, the ticket's case, the report's.
CASES = ("control", "upper", "both")
SEGMENTS = 1312
TAPER = "1 deg"
TANGENT = math.tan(math.radians(1.0))
# Slack of the boxes' measures (mm, the import's geometric tolerance) and
# relative slack of the volumes.
SLACK = 0.01
TOLERANCE = 1e-6
# The kernel class names an error must not show a person.
KERNEL_WORDS = ("Standard_", "gp_Dir", "terminate", "BRepCheck_")


def cli_run(cli, work, case, steps, design, preview=None, query=None):
    """mitcad-cli run --json of `steps` on `design`, optionally with a
    preview of a command and a query: (report, preview answer, query
    answer), each None when not there. A run ended by a signal or an abort
    fails the test; another failing exit is a command's error, returned as
    the report {"command_error": output}."""
    script = os.path.join(work, f"{case}-script.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump([{"comment": f"mitcad#2881: {case}."}] + steps, f, indent=1)
    arguments = [cli, "run", script, "--json", "--open", design]
    answers = {}
    for key, request in (("preview", preview), ("query", query)):
        if request is None:
            continue
        asked = os.path.join(work, f"{case}-{key}.json")
        with open(asked, "w", encoding="utf-8") as f:
            json.dump(request, f, indent=1)
        answers[key] = os.path.join(work, f"{case}-{key}-answer.json")
        # No answer of an earlier run is read by mistake.
        with open(answers[key], "w", encoding="utf-8") as f:
            f.write("")
        arguments += [f"--{key}", asked, answers[key]]
    done = timed_run(case, arguments, cwd=work, env=dict(os.environ, MITCAD_TAPER_TRACE="1"))
    output = f"{done.stdout}{done.stderr}"
    # A signal (negative), the shell's 128 + signal of a wrapper (the
    # packaged cli), or std::terminate's abort.
    if done.returncode < 0 or done.returncode >= 128:
        fail(f"{case}: mitcad-cli ended by a signal or an abort ({done.returncode}):\n{output[-4000:]}")
    if done.returncode != 0:
        return {"command_error": output}, None, None
    try:
        report = json.loads(done.stdout)
    except ValueError:
        fail(f"{case}: mitcad-cli printed no JSON report:\n{output[-4000:]}")
    result = [report]
    for key in ("preview", "query"):
        if key not in answers:
            result.append(None)
            continue
        with open(answers[key], encoding="utf-8") as f:
            text = f.read()
        check(text.strip(), f"{case}: mitcad-cli wrote no {key} answer")
        result.append(json.loads(text))
    return tuple(result)


def outlines(cli, work, design):
    """The two outlines' regions of Sketch1, upper first: [(region, area,
    center)]."""
    _, _, profiles = cli_run(cli, work, "profiles", [], design,
                             query={"query": "profiles", "sketch": SKETCH, "measures": True})
    check(isinstance(profiles, list), f"the profiles query answered {str(profiles)[:400]}")
    found = [(p["region"], float(p["area"]), p["center"]) for p in profiles
             if p.get("outline") and float(p.get("area", 0.0)) > 10000.0]
    check(len(found) == 2, f"Sketch1 has {len(found)} outlines of more than 10000 mm2, not 2")
    found.sort(key=lambda r: -r[2][1])
    holes = [p for p in profiles if not p.get("outline")]
    print(f"ok   Sketch1: two outlines of {found[0][1]:.3f} and {found[1][1]:.3f} mm2, "
          f"{len(holes)} holes' discs beside them")
    return found


def extrude(regions, distance):
    """The Extrude panel's definition: New Body, One Side, the taper."""
    return {"type": "extrude",
            "profiles": [{"sketch": SKETCH, "region": region} for region in regions],
            "extent": {"type": "distance", "distance": distance, "taper": TAPER},
            "operation": "new_body"}


def explained(case, error):
    """A failed taper's error says what is wrong in words."""
    check(isinstance(error, str) and error.strip(), f"{case}: the Extrude failed without an error")
    check("the taper " in error,
          f"{case}: the Extrude failed with an error that is not the taper's: {error[:400]}")
    for word in KERNEL_WORDS:
        check(word not in error, f"{case}: the Extrude's error shows {word}: {error[:400]}")


def feature_entry(report, case):
    features = [f for f in report["timeline"]["features"] if f.get("type") == "extrude"]
    check(len(features) == 1, f"{case}: {len(features)} extrudes on the timeline, not 1")
    return features[0]


def check_case(cli, work, design, sketch_span, case, regions, areas, distance, expect_ok=False):
    """The Extrude of `regions` previewed and then added; its outcome
    checked as the module says. Returns "built" or "refused"."""
    definition = extrude(regions, distance)
    command = {"cmd": "add_feature", "def": definition}
    report, preview, _ = cli_run(cli, work, f"{case}-preview", [], design, preview=command)
    if "command_error" in report:
        # The preview refused as a command (mitcad-cli's last line).
        preview = {"status": "error", "error": report["command_error"].strip().splitlines()[-1]}
    check(isinstance(preview, dict) and "status" in preview,
          f"{case}: the preview answered {str(preview)[:400]}")
    if preview["status"] != "ok":
        check(not expect_ok, f"{case}: the preview failed: {preview.get('error')}")
        explained(f"{case} (preview)", preview.get("error"))
        report, _, _ = cli_run(cli, work, f"{case}-added", [command], design)
        if "command_error" in report:
            explained(f"{case} (added)", report["command_error"].strip().splitlines()[-1])
        else:
            entry = feature_entry(report, case)
            check(entry.get("status") == "error",
                  f"{case}: the preview failed, the added Extrude is {entry.get('status')}")
            explained(f"{case} (added)", entry.get("error"))
            check(not report.get("bodies"), f"{case}: the failed Extrude left bodies")
        print(f"ok   {case}: the preview and the Extrude fail in words: {preview['error'][:160]}")
        return "refused"

    made = [b["uid"] for b in preview.get("bodies", []) if b.get("changed")]
    check(len(made) == len(regions),
          f"{case}: the preview made {len(made)} bodies of {len(regions)} outlines: {made}")
    report, _, checked = cli_run(cli, work, f"{case}-added", [command], design,
                                 query={"query": "check_geometry", "bodies": made, "intersections": False})
    check("command_error" not in report,
          f"{case}: the preview built, adding the Extrude failed: {report.get('command_error', '')[-2000:]}")
    entry = feature_entry(report, case)
    check(entry.get("status") == "ok",
          f"{case}: the preview built, the added Extrude is {entry.get('status')}: {entry.get('error')}")
    bodies = {b["uid"]: b for b in report.get("bodies", [])}
    check(sorted(bodies) == sorted(made), f"{case}: the bodies {sorted(bodies)}, the preview's {sorted(made)}")
    for result in checked.get("bodies", []):
        check(result.get("kind") == "solid", f"{case}: {result.get('body')} is {result.get('kind')}, not a solid")
        check(result.get("valid") is True, f"{case}: the kernel's checker finds {result.get('body')} invalid")
    invalid = [f for f in checked.get("findings", []) if f.get("severity") == "invalid"]
    check(not invalid, f"{case}: check_geometry finds {len(invalid)} faults, such as "
                       f"{json.dumps(invalid[0])[:400] if invalid else ''}")
    check(len(checked.get("bodies", [])) == len(made), f"{case}: check_geometry checked "
                                                       f"{len(checked.get('bodies', []))} of {len(made)} bodies")

    grow = distance * TANGENT
    total = 0.0
    for uid, body in sorted(bodies.items()):
        check(body.get("kind") == "solid", f"{case}: {uid} is {body.get('kind')}, not a solid")
        low, high = body["bbox"]["min"], body["bbox"]["max"]
        height = high[2] - low[2]
        check(abs(height - distance) <= SLACK,
              f"{case}: {uid} is {height:.6f} mm high, not {distance} mm")
        width = high[0] - low[0]
        check(sketch_span - SLACK <= width <= sketch_span + 2.0 * grow + SLACK,
              f"{case}: {uid} is {width:.6f} mm wide; the profile is {sketch_span:.6f} mm, "
              f"at most {sketch_span + 2.0 * grow:.6f} mm tapered")
        total += float(body["volume"])
    prism = sum(areas) * distance
    check(total >= prism * (1.0 - TOLERANCE),
          f"{case}: {total:.3f} mm3 is less than the untapered prism's {prism:.3f} mm3")
    print(f"ok   {case}: the preview and the Extrude build {len(made)} valid solids of {total:.3f} mm3 "
          f"(the untapered prism {prism:.3f} mm3)")
    return "built"


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--packaged", action="store_true")
    parser.add_argument("--case", choices=CASES, action="append",
                        help="only these cases (each a ctest of its own, mitcad#4858); all without it")
    options = parser.parse_args()
    cases = options.case or (["control", "upper"] if options.packaged else list(CASES))
    work = os.path.abspath(options.work)
    design = find_design(work, FOLDER, SKIP, ids=(DESIGN, ARCHIVE))
    if design is None:
        return 0
    stored = load(design)
    features = stored.get("features", [])
    check([(f.get("uid"), f.get("type")) for f in features] == [(SKETCH, "sketch")],
          f"the design's features are {[(f.get('uid'), f.get('type')) for f in features]}")
    lines = [e for e in features[0].get("entities", []) if e.get("type") == "line"]
    check(len(lines) == SEGMENTS, f"Sketch1 has {len(lines)} lines, not {SEGMENTS}")
    xs = [e["at"][0] for e in features[0]["entities"] if e.get("type") == "point"]
    # Both outlines span the sketch's whole width (their holes lie inside).
    span = max(xs) - min(xs)

    (upper, upper_area, _), (lower, lower_area, _) = outlines(options.cli, work, design)
    outcomes = {}
    if "control" in cases:
        outcomes["control"] = check_case(options.cli, work, design, span, "both outlines at 10 mm",
                                         [upper, lower], [upper_area, lower_area], 10.0, expect_ok=True)
    if "upper" in cases:
        outcomes["one"] = check_case(options.cli, work, design, span, "the upper outline at 100 mm",
                                     [upper], [upper_area], 100.0)
    if "both" in cases:
        outcomes["both"] = check_case(options.cli, work, design, span, "both outlines at 100 mm",
                                      [upper, lower], [upper_area, lower_area], 100.0)
    print("ok   mitcad-cli went on through every case: "
          + ", ".join(f"{case} {outcome}" for case, outcome in outcomes.items()))
    return 0


if __name__ == "__main__":
    sys.exit(main())
