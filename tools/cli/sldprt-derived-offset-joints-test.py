# SPDX-License-Identifier: MIT
"""Derived offsets of sketches on the parts' faces (mitcad#5533; never
committed): parts of the private .sldprt corpus under MITCAD_SLDPRT_CORPUS,
each found by its size and content id (the first 8 hex digits of its
SHA-256).

The first, one of a family of similar parts: a sketch on one of its faces
holds an offset by 14 mm of an arc and a spline that run on smoothly; the
sketch reader names it by its stored points with the curves converted from
the model's edges read. The replay makes it a derived offset (MitCad's
offset of the source chain, `sketch::groups::spline_offset`). The file's
offset spline lies within 0.01 mm of the exact offset, so its results meet
where it crosses the arc's offset, about 0.09 mm along the curves from
where MitCad's offset joins them; the replay measures that joint by how far
the file's point lies from the solved curves (`features::offset_joints`),
and the sketch comes in with the offset.

Three more, one of each group the closing review found refused because a
relation or dimension named a point the derived offset computes (the
model's words "k6: p9", "k1: p2", "k2: p6"): their relations at the result
splines' ends now name points of the sketch held there
(`sketch::derived_points`).

Each is imported with mitcad-cli import-sldprt --check --report: its
history is replayed, and no sketch's replay notes say that an offset was
left out because MitCad's offset does not make the file's corners. Skipped
when the variable is not set or none of the parts is found; a part not
found is named and left out.

python3 sldprt-derived-offset-joints-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys

# The parts by content id and size in bytes.
PARTS = [
    ("223ced11", 619520),  # joints where the file's offset curves cross
    ("1a1226f2", 704512),  # was refused: k6 named the computed p9, then a
    # point held at a trimmed inner corner (k2: p11)
    ("99b0fbb3", 756224),  # was refused: k1 named the computed p2
    ("2884828b", 638464),  # was refused: k2 named the computed p6
]
LEFT_OUT = "left out: an offset whose corners MitCad's offset does not make as the file's"
SKIP = "sldprt derived offset joints: skipped"


def find_parts():
    """The parts' paths under MITCAD_SLDPRT_CORPUS by content id, or None
    after the skip line."""
    roots = os.environ.get("MITCAD_SLDPRT_CORPUS", "")
    if not roots:
        print(f"{SKIP} (MITCAD_SLDPRT_CORPUS is not set)")
        return None
    sizes = {size for _, size in PARTS}
    wanted = {part for part, _ in PARTS}
    found = {}
    for root in roots.split(os.pathsep):
        for folder, _, names in os.walk(root):
            for name in sorted(names):
                if not name.lower().endswith(".sldprt"):
                    continue
                path = os.path.join(folder, name)
                try:
                    if os.path.getsize(path) not in sizes:
                        continue
                    with open(path, "rb") as f:
                        data = f.read()
                except OSError:
                    continue
                part = hashlib.sha256(data).hexdigest()[:8]
                if part in wanted:
                    found.setdefault(part, path)
    if not found:
        print(f"{SKIP} (none of the parts under MITCAD_SLDPRT_CORPUS)")
        return None
    for part, _ in PARTS:
        if part not in found:
            print(f"part {part}: not under MITCAD_SLDPRT_CORPUS, left out")
    return [(part, found[part]) for part, _ in PARTS if part in found]


def check(cli, work, part, path):
    """Whether the part's history is replayed with no derived offset left
    out; prints each sketch's notes."""
    folder = os.path.join(work, part)
    os.makedirs(folder, exist_ok=True)
    report = os.path.join(folder, "report.json")
    run = subprocess.run(
        [cli, "import-sldprt", path, "--check", "--report", report],
        capture_output=True,
        text=True,
        timeout=60,
    )
    if not os.path.isfile(report):
        print(run.stdout[-4000:])
        print(run.stderr[-4000:])
        print(f"FAIL: the import of the part {part} wrote no report (exit {run.returncode})")
        return False
    with open(report, encoding="utf-8") as f:
        history = json.load(f).get("history") or {}
    replay = history.get("replay") or {}
    sketches = [i for i in replay.get("items") or [] if i.get("type") == "Sketch"]
    if not history.get("replayed") or not sketches:
        print(f"FAIL: the part {part}'s history was not replayed: {replay.get('replay_result')}")
        return False
    lines = (replay.get("text") or "").splitlines()
    ok = True
    for item in sketches:
        index = item.get("index")
        notes = ""
        for line in lines:
            if re.match(rf"^ *{index} ", line) and " -> " in line:
                notes = line.split(" -> ", 1)[1]
                break
        print(f"part {part}: sketch #{index}: {item.get('outcome')}: {notes}")
        if LEFT_OUT in notes:
            print(f"FAIL: sketch #{index} of the part {part} came in without its derived offset")
            ok = False
    return ok


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("--cli", required=True)
    ap.add_argument("--work", required=True)
    args = ap.parse_args()
    parts = find_parts()
    if parts is None:
        return 0
    failed = False
    for part, path in parts:
        if not check(args.cli, args.work, part, path):
            failed = True
    if failed:
        return 1
    print("sldprt derived offset joints: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
