# SPDX-License-Identifier: MIT
"""Where the final bodies' boolean differences spend their time (mitcad#5280;
the design is never committed). A probe: it prints figures and never fails.

The design 5ef2dbd5 is found by its content id (the first 8 hex digits of
its SHA-256) under MITCAD_F3D_MODELS and MITCAD_F3D_BACKUP (each one folder
or several separated by ':' or ';'). Its final plate's comparison with the
stored body ran its boolean differences to the end of the comparison's time
in every check (10 s on the import's clock, up to 40 s on the wall clock
under load), and the trace's cuts of it stopped at their 4 s.

The design is imported with the import's trace and its final bodies written
with the stored ones (MITCAD_IMPORT_DUMP_FINAL); the comparison's trace
lines are printed, then for each pair of bodies test_probe_compare_booleans'
lines: the time of each stage of both cuts (a - b and b - a, a the replay's
body, b the file's) and the face pairs whose intersection takes a quarter
of a second or more, the slowest last. Each body's probe stops after
PROBE_SECONDS; what it printed by then is printed.

Skipped when the design is not there.

  python3 f3d-compare-booleans-probe-test.py --cli <mitcad-cli>
          --probe <test_probe_compare_booleans> --work <folder>
"""

import argparse
import glob
import hashlib
import os
import re
import subprocess
import sys

DESIGN = "5ef2dbd5"  # the design, by its content id
SKIP = "f3d compare booleans probe: skipped"
CUT_SECONDS = "30"  # each cut's time in the probe
PROBE_SECONDS = 300  # each pair of bodies' probe in all
TRACE = re.compile(r"^import: (comparing |deviation of |compared in |\S+: material only in the replay)")


def content_id(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()[:8]


def folders():
    text = os.environ.get("MITCAD_F3D_MODELS", "") + ":" + os.environ.get("MITCAD_F3D_BACKUP", "")
    return [f for f in text.replace(";", ":").split(":") if f and os.path.isdir(f)]


def find(wanted):
    for root in folders():
        for here, _, files in os.walk(root):
            for name in sorted(files):
                if name.lower().endswith(".f3d"):
                    path = os.path.join(here, name)
                    if content_id(path) == wanted:
                        return path
    return None


def probe(program, replay, stored, out_path):
    """The probe's lines on one pair of bodies, those printed by its time
    limit when it stops there."""
    with open(out_path, "w", encoding="utf-8") as out:
        try:
            done = subprocess.run([program, replay, stored, "--seconds", CUT_SECONDS, "--pairs",
                                   "--most", "20", "--report", "0.25"],
                                  stdout=out, stderr=subprocess.STDOUT, timeout=PROBE_SECONDS)
            ending = f"exit {done.returncode}"
        except subprocess.TimeoutExpired:
            ending = f"stopped after {PROBE_SECONDS} s"
    with open(out_path, encoding="utf-8", errors="replace") as f:
        return f.read().splitlines(), ending


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--probe", required=True)
    parser.add_argument("--work", required=True)
    options = parser.parse_args()
    design = find(DESIGN)
    if design is None:
        print(f"{SKIP} (no design {DESIGN} under MITCAD_F3D_MODELS or MITCAD_F3D_BACKUP)")
        return 0
    work = os.path.abspath(options.work)
    dump = os.path.join(work, "final")
    os.makedirs(dump, exist_ok=True)
    # (Files of an earlier run are overwritten, none removed: the bodies'
    # names are the file's, the same each run.)
    environment = dict(os.environ, MITCAD_IMPORT_TRACE="1", MITCAD_IMPORT_DUMP_FINAL=dump)
    environment.pop("MITCAD_IMPORT_DUMP", None)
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
            print(f"note {line[:600]}")
    replays = sorted(glob.glob(os.path.join(dump, "final-*.replay.0.bin")))
    if not replays:
        print(f"note {DESIGN}: no final bodies written")
    for replay in replays:
        stem = replay[: -len(".replay.0.bin")]
        stored = stem + ".file.0.bin"
        if not os.path.exists(stored):
            continue
        name = os.path.basename(stem)
        lines, ending = probe(options.probe, replay, stored, stem + ".probe.txt")
        print(f"note {name} (a: the replay's body, b: the file's): the probe's {len(lines)} lines, {ending}")
        for line in lines:
            print(f"note {name}: {line}")
    print("ok   a probe: its figures above, nothing checked")
    return 0


if __name__ == "__main__":
    sys.exit(main())
