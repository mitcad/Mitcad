# SPDX-License-Identifier: MIT
"""The crest of a six-turn helical thread rounded away, on the reporter's
design of MitCad Cloud report #2741 (mitcad#8050, never committed), with the
real kernel.

The design lies in `cloud-2741/` under MITCAD_MITCAD_REPORTED, found by its
archive's content id. A 4 x 10 mm rectangle runs six turns round a bar; the
thread's roots are rounded with 3 mm, the bar is bevelled and bored. The
reporter picked the two edges of the thread's crest in one set, Tangent Chain
on, Rolling Ball corners. `--case`: `full_round`, their Full Round, and
`constant`, a constant fillet with the same radius. The two roundings touch
along the crest's middle, and 0.014 mm of each flank is left between them and
the roots' roundings.

Three mitcad-cli runs a case, each timed: the panel's preview, the fillet
committed, and the saved design opened and computed again. Each gives the
fillet without a notice (built 0.1 % smaller it says so), one valid closed
solid of one volume, no face of the crest alone, and the crest's name on the
roundings for a full round, so that references to it still hold.

What the kernel was given, how each of its tries ended and how long it took is
printed (MITCAD_DRESSUP_TRACE=contours, MITCAD_DRESSUP_TRIES). A notice or a face
of the crest left does not end the test at once: all three runs are made, and
the failure's one line, which is what a report quotes, has their times and why
the kernel gave way at the exact size. Skipped when
the folder or the design is not there.

  python3 fillet-helix-crest-reported-test.py --cli <mitcad-cli> --work <folder> --case <case>
"""

import argparse
import json
import math
import os
import sys
import time

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
from reported_designs import check, fail, find_design, load, timed_run  # noqa: E402

FOLDER = "cloud-2741"
ARCHIVE = "1ad2336b"
SKIP = "fillet helix crest reported: skipped"

BODY = "F3.b0"
FILLET = "F8050"
CREST = "F3:side(c3["
FLANKS = ("F3:side(c2[", "F3:side(c4[")
CREST_AT = 20.0  # mm from the X axis
WIDE = 4.0
RISE = 74.5 / 6.0 / (2.0 * math.pi)  # mm along the axis, a radian
SAME = 1e-6  # relative: volumes of one body
TRACES = ("dressup-", "ChFi3d", "MITCAD_TRACE", "fillet ride pair:")
TRACE_LINES = 400  # printed at most, a run
TRACE_WIDTH = 600
GAVE_WAY = " at its exact size: "  # in the trace's line of why the exact size was not built
REASON_WIDTH = 110  # characters of it on the failure's line (a report quotes 300)


def ball():
    """The radius of the ball that touches the crest and both flanks (each the
    screw of a line across the axis)."""
    def to_flank(at):
        return min(math.hypot(RISE * t + WIDE / 2.0, at * math.sin(t))
                   for t in (1e-5 * i for i in range(-4000, 4001)))
    low, high = 1.0, WIDE / 2.0
    for _ in range(40):
        r = (low + high) / 2.0
        low, high = (r, high) if to_flank(CREST_AT - r) > r else (low, r)
    return (low + high) / 2.0


def items(answer, key):
    return answer.get(key) or [] if isinstance(answer, dict) else answer or []


def session(cli, work, name, design, steps, ran, save=None):
    """The answers of one timed mitcad-cli run; its traces are printed, and
    `ran` gets its time and why an exact size gave way in it, if one did."""
    script = os.path.join(work, f"{name}-script.json")
    answers = os.path.join(work, f"{name}-answers.json")
    with open(script, "w", encoding="utf-8") as f:
        json.dump(steps, f, indent=1)
    arguments = [cli, "run", script, "--open", design, "--answers", answers]
    if save is not None:
        arguments += ["--save", save]
    began = time.monotonic()
    done = timed_run(name, arguments, env=dict(os.environ, MITCAD_DRESSUP_TRACE="contours", MITCAD_DRESSUP_TRIES="1",
                                               MITCAD_TRACE_FILLET_WALK="1"))
    reasons = [line.split(GAVE_WAY, 1)[1].strip() for line in done.timing.splitlines() if GAVE_WAY in line]
    ran.append((name, time.monotonic() - began, reasons[0] if reasons else None))
    traced = [line for line in done.timing.splitlines() if FILLET in line or line.startswith(TRACES[1:])]
    for line in traced[:TRACE_LINES]:
        print(f"  {line[:TRACE_WIDTH]}")
    if len(traced) > TRACE_LINES:
        print(f"  ... {len(traced) - TRACE_LINES} more lines")
    if done.returncode != 0:
        words = [line.strip() for line in done.stderr.splitlines() if line.strip() and not line.startswith(TRACES)]
        fail(f"{name}: mitcad-cli run failed ({done.returncode}): {' '.join(words[-3:])[-200:]}\n"
             f"{done.stdout[-4000:]}{done.stderr[-4000:]}")
    return load(answers)


def said(answer):
    return [str(n.get("message") or "") for n in items(answer, "notices") if isinstance(n, dict)]


def main():
    sys.stdout.reconfigure(line_buffering=True)
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--case", required=True, choices=("full_round", "constant"))
    args = parser.parse_args()
    work = os.path.abspath(args.work)
    design = find_design(work, FOLDER, SKIP, ids=(ARCHIVE,))
    if design is None:
        return

    as_saved = session(args.cli, work, "as-saved", design,
                       [{"query": {"query": "edges", "body": BODY, "geometry": True}},
                        {"query": {"query": "bodies", "volumes": True}}], [])
    crest = [e for e in items(as_saved[0], "edges") if CREST in e["name"]]
    for e in crest:
        print(f"  an edge of the crest: {e['name']}, {e.get('curve')}, {e.get('length')} mm")
    picks = []
    for flank in FLANKS:
        along = [e["name"] for e in crest if flank in e["name"]]
        check(along, f"no edge between the crest and {flank}…")
        picks.append(along[0])
    radius = ball()
    print(f"the ball that touches the crest and both flanks: {radius:.9f} mm")
    size = {"type": "full_round"} if args.case == "full_round" else {"type": "constant", "radius": radius}
    # (A preview takes no uid: the feature is not made yet.)
    shown_command = {"cmd": "add_feature", "name": FILLET,
                     "def": {"type": "fillet", "body": BODY, "rolling_ball_corners": True,
                             "sets": [{"edges": picks, "size": size, "tangent_chain": True}]}}
    command = dict(shown_command, uid=FILLET)
    queries = [{"query": {"query": "feature", "uid": FILLET}},
               {"query": {"query": "bodies", "volumes": True}},
               {"query": {"query": "check_geometry", "bodies": [BODY], "intersections": False}},
               {"query": {"query": "faces", "body": BODY, "geometry": True}}]

    def volume(answer):
        return {b["uid"]: b.get("volume") for b in items(answer, "bodies")}[BODY]

    before = volume(as_saved[1])
    ran = []  # (run, seconds, why the exact size gave way)
    late = []  # what is wrong, said when all three runs are made

    def check_built(when, given):
        feature = given[0]
        print(f"  {when}: {feature.get('status')}: {feature.get('error')}; notices: {said(feature)}")
        check(feature.get("status") == "ok", f"{when}: the fillet is {feature.get('status')}: {feature.get('error')}")
        if said(feature):
            late.append(f"{when} has notices")
        bodies = items(given[2], "bodies")
        check(len(bodies) == 1 and bodies[0].get("kind") == "solid" and bodies[0].get("valid"),
              f"{when}: not one valid solid: {str(bodies)[:600]}")
        made = volume(given[1])
        check(made < before, f"{when}: the rounding takes no material: {before} to {made}")
        faces = [f.get("names") or [] for f in items(given[3], "faces")]
        rounding = [n for n in faces if any(x.startswith(f"{FILLET}:fillet(") for x in n)]
        named = [n for n in faces if any(x.startswith(CREST) for x in n)]
        check(rounding, f"{when}: no face of the rounding")
        if not all(n in rounding for n in named):
            late.append(f"{when} a face of the crest is left")
        check(named or args.case == "constant", f"{when}: the crest's name is on no face")
        return made

    shown = session(args.cli, work, "preview", design, [{"preview": shown_command}], ran)[0]
    print(f"  preview: {shown.get('status')}: {shown.get('error')}; notices: {said(shown)}")
    check([b["uid"] for b in items(shown, "bodies") if b.get("changed")] == [BODY],
          f"the preview does not change {BODY} alone: {str(shown)[:600]}")
    if said(shown):
        late.append("the preview has notices")

    saved = os.path.join(work, "rounded.mitcad")
    made = check_built("committed", session(args.cli, work, "commit", design, [command] + queries, ran, save=saved)[1:])
    again = check_built("computed again",
                        session(args.cli, work, "reopened", saved, [{"cmd": "recompute", "all": True}] + queries, ran)[1:])
    times = ", ".join(f"{name} {seconds:.1f} s" for name, seconds, _ in ran)
    reason = next((why for _, _, why in ran if why), "no reason traced")
    check(not late, f"{times}; exact size: {reason[:REASON_WIDTH]}; {'; '.join(late)}")
    check(abs(again - made) <= SAME * made, f"computed again the body has {again} mm3, not {made}")
    print(f"ok   {args.case}: previewed, committed and computed again: one valid solid of {made} mm3, {before - made} taken; {times}")


if __name__ == "__main__":
    main()
