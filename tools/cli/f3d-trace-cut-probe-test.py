# SPDX-License-Identifier: MIT
"""The exact cuts of the import trace's two nearly coincident final bodies
(mitcad#5505, narrowed in mitcad#5583; the design is never committed).

The design 3282222f is found by its content id (the first 8 hex digits of
its SHA-256) under MITCAD_F3D_CORPUS, MITCAD_F3D_MODELS and
MITCAD_F3D_BACKUP (each one folder or several separated by ':' or ';').
Its final body F2.b0 and the stored body lie 0.0001 mm apart wherever the
comparison measures them (the tapped bores' stored radius rounded). The
exact cut of the replay's body less the file's gave three solids turned
inside out (-4.44 mm3): a generatrix of the file's quarter cones, running
to the cone's apex, got a p-curve on the replay's cone that crossed the
face diagonally (port patch 5583), so the two cones were not found the
same face.

The design is imported with the import's trace and its final bodies
written with the stored ones (MITCAD_IMPORT_DUMP_FINAL); the trace's lines
of the body are printed, then test_probe_trace_cut runs OCCT's exact cut
alone with the kernel's options on the two bodies (a the replay's, b the
file's), a - b and b - a, each with the time of each stage of its
intersection (the stage "rest" is mostly the section edges' blocks), of
its build, and its pieces with their signed volumes. Fails when a cut
stops (CUT_SECONDS), fails or gives a solid turned inside out
(--expect-positive), or when the import writes no pair of bodies; the
times are printed, not checked.

Skipped when the design is not there.

  python3 f3d-trace-cut-probe-test.py --cli <mitcad-cli>
          --cut-probe <test_probe_trace_cut> --work <folder>
"""

import argparse
import glob
import hashlib
import os
import re
import subprocess
import sys

DESIGN = "3282222f"  # the design, by its content id
BODY = "F2_b0"  # the replay's body, as the dump's file names write it
SKIP = "f3d trace cut probe: skipped"
CUT_SECONDS = "120"  # each cut's time in the probe
PROBE_SECONDS = 900  # the program's time in all
LINE = 1500  # characters of a printed line at most
TRACE = re.compile(r"^import: (comparing |deviation of |compared in |F2\.b0: |geometry: compare)")


def content_id(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()[:8]


def folders():
    text = ":".join(os.environ.get(v, "") for v in ("MITCAD_F3D_CORPUS", "MITCAD_F3D_MODELS", "MITCAD_F3D_BACKUP"))
    return [f for f in text.replace(";", ":").split(":") if f and os.path.isdir(f)]


def find(wanted):
    for root in folders():
        for here, dirs, files in os.walk(root):
            dirs.sort()
            for name in sorted(files):
                if name.lower().endswith(".f3d"):
                    path = os.path.join(here, name)
                    if content_id(path) == wanted:
                        return path
    return None


def run(command, out_path, environment):
    """A program's lines (stdout and stderr), those printed by its time
    limit when it stops there, and its exit code (None when stopped)."""
    with open(out_path, "w", encoding="utf-8") as out:
        try:
            done = subprocess.run(command, stdout=out, stderr=subprocess.STDOUT, timeout=PROBE_SECONDS,
                                  env=environment)
            code = done.returncode
        except subprocess.TimeoutExpired:
            code = None
    with open(out_path, encoding="utf-8", errors="replace") as f:
        return f.read().splitlines(), code


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--cut-probe", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    design = find(DESIGN)
    if design is None:
        print(f"{SKIP} (no design {DESIGN} under MITCAD_F3D_CORPUS, MITCAD_F3D_MODELS or MITCAD_F3D_BACKUP)")
        return 0
    work = os.path.abspath(options.work)
    dump = os.path.join(work, "final")
    os.makedirs(dump, exist_ok=True)
    # (Files of an earlier run are overwritten, none removed: the bodies'
    # names are the same each run.)
    environment = dict(os.environ, MITCAD_IMPORT_TRACE="1", MITCAD_IMPORT_DUMP_FINAL=dump)
    environment.pop("MITCAD_IMPORT_DUMP", None)
    environment.pop("MITCAD_BOOLEAN_TRACE", None)
    done = subprocess.run([options.cli, "import-f3d", design, "--report", os.path.join(work, "report.json"),
                           "--hang-limit", "600"],
                          capture_output=True, text=True, encoding="utf-8", errors="replace",
                          env=environment)
    out = (done.stdout or "") + (done.stderr or "")
    with open(os.path.join(work, "import-output.txt"), "w", encoding="utf-8") as f:
        f.write(out)
    print(f"note {DESIGN}: the import exited with {done.returncode}")
    for line in out.splitlines():
        if TRACE.match(line):
            print(f"note {line[:LINE]}")
    replays = sorted(glob.glob(os.path.join(dump, f"final-*-{BODY}.replay.0.bin")))
    pairs = [(r, r[: -len(".replay.0.bin")] + ".file.0.bin") for r in replays]
    pairs = [(r, s) for r, s in pairs if os.path.exists(s)]
    if not pairs:
        print(f"FAIL {DESIGN}: no final pair of {BODY} written")
        return 1
    failed = False
    for replay, stored in pairs:
        stem = replay[: -len(".replay.0.bin")]
        name = os.path.basename(stem)
        command = [options.cut_probe, replay, stored, "--seconds", CUT_SECONDS, "--no-kernel", "--fuzzy", "0",
                   "--expect-positive"]
        lines, code = run(command, stem + ".cuts.txt", dict(os.environ))
        ending = f"exit {code}" if code is not None else f"stopped after {PROBE_SECONDS} s"
        print(f"note {name} exact cuts (a: the replay's body, b: the file's): {len(lines)} lines, {ending}")
        for line in lines:
            print(f"note {name}: {line[:LINE]}")
        if code != 0:
            print(f"FAIL {name}: an exact cut stopped, failed or gave a solid turned inside out ({ending})")
            failed = True
        else:
            print(f"ok   {name}: both exact cuts finished, no solid turned inside out")
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
