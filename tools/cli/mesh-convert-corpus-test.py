# SPDX-License-Identifier: MIT
"""Convert Mesh's Faceted solid on six STL files of OCCT's published test
data (mitcad#3229, follow-up of mitcad#3085 and mitcad#3166; never
committed; read from MITCAD_OCCT_TEST_DATA, folders separated by ':').

Each file, as a reporter did it: imported (`import_file`), converted with
Convert Mesh in Faceted solid mode at a weld of 0.1 mm (`mesh_convert`
on `F1.b0`, `"mode": "faceted"`, `"tolerance": 0.1`) and its new body
`F2.b0` exported to STEP. Each must end in one of two ways:

- converted and exported: `mitcad-cli run` succeeds and the STEP file
  starts with its ISO 10303-21 header and holds a closed shell;
- refused by the conversion (the script's add_feature step, never the
  import or the export), in words: the message a person reads (the
  agents' text up to " (the geometry kernel's first note: ", which is
  their detail only, `features/mesh_convert.rs` `not_closed`) names no
  id, topological name, numbered face, edge, vertex or triangle, or
  point, and says that nothing was converted or what Faceted solid needs.

A crash, a time-out, a failed import or export, or an empty or missing
STEP file fails the test. One line per file says what happened (the
results of mitcad#3229), also written to `results.tsv` in the work folder.

Skipped when MITCAD_OCCT_TEST_DATA is not set or has none of the files; a
file that is not there is skipped and said so.

  python3 mesh-convert-corpus-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import os
import re
import subprocess
import sys
import time

import test_time_scale

SKIP = "mesh convert corpus: skipped"
TIMEOUT = test_time_scale.limit(1200)  # seconds per file
WELD = 0.1

# The files, by their path under one of MITCAD_OCCT_TEST_DATA's folders.
FILES = [
    "others/b23.stl",
    "stl/propeller.stl",
    "stl/TR12J_OCC.stl",
    "stl/motor.stl",
    "stl/bearing.stl",
    "stl/head.stl",
]

# The agents' detail that follows the message of a closed-solid refusal.
DETAIL = " (the geometry kernel's first note: "

# What a person's message must not name (docs/ui-conventions.md, "What a
# message says"; the model's user_text_leaks, and the numbered faces and
# edges of the kernel's notes, mitcad#3166).
LEAKS = [
    re.compile(r"\b[EVr]\{"),  # a topological name
    re.compile(r"\bF\d+(\.b\d+)?\b"),  # a feature's or a body's uid
    re.compile(r"\b[kpcr]\d+\b"),  # a sketch's entity, constraint or region
    re.compile(r"\b\w+:\w+\("),  # a face name such as F2:import(
    re.compile(r"#\d+"),  # a numbered item
    re.compile(r"\b(face|edge|vertex|triangle|shell|wire|solid)\s+(no\.?\s*)?\d+\b", re.I),
    re.compile(r"\(\s*-?\d+(\.\d+)?\s*,\s*-?\d+(\.\d+)?\s*,\s*-?\d+(\.\d+)?\s*\)"),  # a point
]
# A refusal says why: nothing converted, or what Faceted solid needs.
SAYS_WHY = re.compile(r"no geometry was converted|Faceted solid (needs|takes)|encloses? no volume|"
                      r"cannot be oriented|shells of the mesh")


def fail(message):
    print(f"mesh convert corpus: FAILED: {message}")
    sys.exit(1)


def find(roots, rel):
    for root in roots:
        path = os.path.join(root, rel)
        if os.path.isfile(path):
            return path
    return None


def closed_shells(step):
    """The STEP file's closed shells (CLOSED_SHELL entities)."""
    with open(step, "r", encoding="latin-1") as f:
        return f.read().count("CLOSED_SHELL(")


def refusal(output):
    """The add_feature step's refusal (steps[1]) from mitcad-cli's error
    line, the feature's name before it taken off; None when another step
    failed."""
    for line in output.splitlines():
        m = re.search(r"steps\[(\d+)\]: (.*)$", line)
        if not m:
            continue
        if m.group(1) != "1":
            return None
        text = m.group(2)
        text = re.sub(r"^\S+?: ", "", text, count=1)  # ConvertMesh1:
        return text.split(DETAIL, 1)[0]
    return None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    args = parser.parse_args()
    roots = [r for r in os.environ.get("MITCAD_OCCT_TEST_DATA", "").split(":") if r]
    if not roots:
        print(f"{SKIP} (MITCAD_OCCT_TEST_DATA is not set)")
        return 0
    found = [(rel, find(roots, rel)) for rel in FILES]
    if not any(path for _, path in found):
        print(f"{SKIP} (MITCAD_OCCT_TEST_DATA has none of the files)")
        return 0
    os.makedirs(args.work, exist_ok=True)
    results = []
    problems = []
    for rel, path in found:
        name = os.path.splitext(os.path.basename(rel))[0]
        if path is None:
            results.append((rel, "skipped", "not in MITCAD_OCCT_TEST_DATA"))
            continue
        step = os.path.join(args.work, f"{name}.step")
        if os.path.exists(step):
            os.replace(step, step + ".old")  # never read a stale export
        script = os.path.join(args.work, f"{name}.json")
        steps = [
            {"cmd": "import_file", "path": path},
            {"cmd": "add_feature",
             "def": {"type": "mesh_convert", "body": "F1.b0", "tolerance": WELD, "mode": "faceted"}},
            {"cmd": "export", "path": step, "bodies": ["F2.b0"]},
        ]
        with open(script, "w", encoding="utf-8") as f:
            json.dump(steps, f, indent=1)
        start = time.monotonic()
        try:
            done = subprocess.run([args.cli, "run", script], capture_output=True, text=True,
                                  encoding="utf-8", errors="replace", timeout=TIMEOUT)
        except subprocess.TimeoutExpired:
            results.append((rel, "timed out", f"after {TIMEOUT} s"))
            problems.append(f"{rel}: no result in {TIMEOUT} s")
            continue
        seconds = time.monotonic() - start
        output = done.stdout + done.stderr
        with open(os.path.join(args.work, f"{name}.out"), "w", encoding="utf-8") as f:
            f.write(output)
        if done.returncode == 0:
            if not os.path.isfile(step) or os.path.getsize(step) == 0:
                results.append((rel, "no STEP", f"run succeeded in {seconds:.0f} s"))
                problems.append(f"{rel}: the run succeeded but wrote no STEP file")
                continue
            with open(step, "rb") as f:
                header = f.read(64)
            shells = closed_shells(step)
            if not header.startswith(b"ISO-10303-21;") or shells == 0:
                results.append((rel, "bad STEP", f"{shells} closed shells"))
                problems.append(f"{rel}: the STEP file is no ISO 10303-21 file with a closed shell")
                continue
            results.append((rel, "converted",
                            f"STEP {os.path.getsize(step)} bytes, {shells} closed shells, {seconds:.0f} s"))
            continue
        text = refusal(output)
        if text is None:
            tail = output.strip().splitlines()[-3:]
            results.append((rel, "failed", " | ".join(tail)[:400]))
            problems.append(f"{rel}: exit {done.returncode}, not a refusal of the conversion: "
                            + " | ".join(tail)[:400])
            continue
        results.append((rel, "refused", f"{text} ({seconds:.0f} s)"))
        leaks = [m.group(0) for p in LEAKS for m in [p.search(text)] if m]
        if leaks:
            problems.append(f"{rel}: the refusal names {leaks}: {text}")
        elif not SAYS_WHY.search(text):
            problems.append(f"{rel}: the refusal does not say why in words: {text}")
    with open(os.path.join(args.work, "results.tsv"), "w", encoding="utf-8") as f:
        for row in results:
            f.write("\t".join(row) + "\n")
    for rel, outcome, what in results:
        print(f"mesh convert corpus: {rel}: {outcome}: {what}")
    if problems:
        fail("\n  " + "\n  ".join(problems))
    if all(outcome == "skipped" for _, outcome, _ in results):
        print(f"{SKIP} (no file ran)")
        return 0
    print("mesh convert corpus: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
