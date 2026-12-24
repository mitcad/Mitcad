# SPDX-License-Identifier: MIT
"""Where the final bodies' boolean differences spend their time (mitcad#5280;
the design is never committed). A probe: it prints figures and never fails.
Two ctests of the twice-daily category (tools/test-categories.tsv,
mitcad#5994), so that a regression can be followed from check to check:
cli.f3d_compare_booleans_bodies (`--part import`) imports the design and
writes its final bodies, cli.f3d_compare_booleans_probe (`--part probe`)
probes them, several at once. In one test, one after another, they took 230
to 270 s of a check. Without --part both run, by hand.

The design 5ef2dbd5 is found by its content id (the first 8 hex digits of
its SHA-256) under MITCAD_F3D_MODELS and MITCAD_F3D_BACKUP (each one folder
or several separated by ':' or ';'). Its final plate's comparison with the
stored body ran its boolean differences to the end of the comparison's time
in every check (10 s on the import's clock, up to 40 s on the wall clock
under load), and the trace's cuts of it stopped at their 4 s.

The design is imported with the import's trace and its final bodies written
with the stored ones (MITCAD_IMPORT_DUMP_FINAL); the comparison's trace
lines are printed, then for each pair of bodies the import's trace says it
wrote (not the files of earlier runs in the folder, mitcad#5868)
test_probe_compare_booleans'
lines: the vertices and edges of the largest tolerances, the time of each
stage of the intersection both cuts (a - b and b - a, a the replay's body,
b the file's) are built from, and the face pairs and the edge/face pairs
whose intersection takes a quarter of a second or more, the slowest last.
The plate's intersection stopped in its edge/face stage after 30 s in
bundle-dev-1046. A pair whose intersection stops is probed once more with
a fuzzy value above the plate's sampled deviation (0.0257 mm), its cuts
only: whether the intersection then finishes, and in what time. A pair's
cuts (then those with the wider fuzzy value) and its face and edge pairs
are probed beside each other, and so are the pairs of bodies, AT_ONCE
probes at most: the times are those of a machine that does other work, as
in every check. Each probe stops after PROBE_SECONDS; what it printed by
then is printed.

Before the probes, the widest edge each item's change added (the trace's
"by the faces each changed" lines, the file's widest beside it) for the
items adding one of WIDEST_SHOWN mm or more, with the item's number, and
the first item whose edge is wider than the import's geometric tolerance:
the replay's plate carries edges of 0.084 mm and vertices of 0.168 mm
where the file's carries 0.007 mm (bundle-dev-1082), and the item that
leaves them is what this names. The slow edge/face pairs also give how far
the edge lies from the face's surface.

Skipped when the design is not there (`--part probe`: when no import wrote
its output to the work folder).

  python3 f3d-compare-booleans-probe-test.py --work <folder>
          [--cli <mitcad-cli>] [--probe <test_probe_compare_booleans>]
          [--part import|probe]
"""

import argparse
import concurrent.futures
import hashlib
import os
import re
import subprocess
import sys

DESIGN = "5ef2dbd5"  # the design, by its content id
SKIP = "f3d compare booleans probe: skipped"
OUTPUT = "import-output.txt"  # the import's output, in the work folder
CUT_SECONDS = "30"  # each cut's time in the probe
PROBE_SECONDS = 300  # each probe of a pair of bodies in all
AT_ONCE = 4  # the probes run at once (the ctest's PROCESSORS)
# The fuzzy value of the second probe of a pair whose intersection stops:
# above the plate's sampled deviation of 0.0257 mm (mitcad#5280).
WIDER_FUZZY = "0.03"
TRACE = re.compile(r"^import: (comparing |deviation of |compared in |\S+: material only in the replay)")
STOPPED = re.compile(r"^intersection [0-9.]+ (stopped|failed)$")
# The trace's line of a final pair the import wrote (dump_final_pair in
# core/import-replay/src/geometric.rs): its file name stem.
WRITTEN = re.compile(r"^import: (?:\[[0-9.]+\] )?.*: the final body and the file's written to .* as (final-[A-Za-z0-9_-]+)$")
# The trace's item lines and the widest edge each item's change added
# beside the file's (mitcad#5280: which item leaves the final plate's edges
# of 0.084 mm and vertices of 0.168 mm, the file's 0.007 mm).
ITEM = re.compile(r"^import: item (\d+): (.*)$")
WIDEST = re.compile(r"^import: (.*): by the faces each changed, .*; the widest edge it added "
                    r"([0-9.]+|NaN) mm, the file's ([0-9.]+|NaN) mm$")
# Widest edges from this are printed; the first item over the import's
# geometric tolerance (0.01 mm, mitcad#224) is named.
WIDEST_SHOWN = 0.001
GEOMETRIC_TOLERANCE = 0.01


def widest_edges(out):
    """The trace's widest edge of each checked definition's change, the
    item's number (the row's #N) and name with it: those of WIDEST_SHOWN mm
    or more, and the first item whose edge is wider than the import's
    geometric tolerance."""
    item = "?"
    shown = 0
    first = None
    for line in out.splitlines():
        found = ITEM.match(line)
        if found:
            item = f"#{found.group(1)} {found.group(2)}"
            continue
        found = WIDEST.match(line)
        if not found:
            continue
        ours = float(found.group(2))
        # (NaN, where the kernel did not tell, fails this too.)
        if not ours >= WIDEST_SHOWN:
            continue
        shown += 1
        words = f"{item}: {found.group(1)}: {ours:.4f} mm, the file's {found.group(3)} mm"
        print(f"note widest edge: {words}")
        if first is None and ours > GEOMETRIC_TOLERANCE:
            first = words
    print(f"note widest edge: {shown} checks of a change adding an edge of {WIDEST_SHOWN} mm or more")
    print(f"note widest edge: the first item adding an edge wider than {GEOMETRIC_TOLERANCE} mm: "
          f"{first or 'none'}")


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


def import_bodies(cli, work):
    """The design imported, its final bodies written beside the stored ones
    and the import's output kept in the work folder; the trace's lines of
    the comparison printed. False when the design is not there."""
    design = find(DESIGN)
    if design is None:
        print(f"{SKIP} (no design {DESIGN} under MITCAD_F3D_MODELS or MITCAD_F3D_BACKUP)")
        return False
    dump = os.path.join(work, "final")
    os.makedirs(dump, exist_ok=True)
    # (Files of an earlier run are overwritten, none removed: the bodies'
    # names are the file's, the same each run.)
    environment = dict(os.environ, MITCAD_IMPORT_TRACE="1", MITCAD_IMPORT_DUMP_FINAL=dump)
    environment.pop("MITCAD_IMPORT_DUMP", None)
    done = subprocess.run([cli, "import-f3d", design, "--report", os.path.join(work, "report.json"),
                           "--hang-limit", "600"],
                          capture_output=True, text=True, encoding="utf-8", errors="replace",
                          env=environment)
    out = (done.stdout or "") + (done.stderr or "")
    with open(os.path.join(work, OUTPUT), "w", encoding="utf-8") as f:
        f.write(out)
    print(f"note {DESIGN}: the import exited with {done.returncode}")
    for line in out.splitlines():
        if TRACE.match(line):
            print(f"note {line[:600]}")
    widest_edges(out)
    return True


def probe(program, replay, stored, out_path, extra):
    """The probe's lines on one pair of bodies, those printed by its time
    limit when it stops there."""
    with open(out_path, "w", encoding="utf-8") as out:
        try:
            done = subprocess.run([program, replay, stored, "--seconds", CUT_SECONDS, "--most", "20",
                                   "--report", "0.25"] + extra,
                                  stdout=out, stderr=subprocess.STDOUT, timeout=PROBE_SECONDS)
            ending = f"exit {done.returncode}"
        except subprocess.TimeoutExpired:
            ending = f"stopped after {PROBE_SECONDS} s"
    with open(out_path, encoding="utf-8", errors="replace") as f:
        return f.read().splitlines(), ending


def probe_cuts(program, replay, stored, stem):
    """The probe's lines on a pair's cuts, and where their intersection
    stops those with the wider fuzzy value (None where it does not)."""
    cuts = probe(program, replay, stored, stem + ".probe.txt", [])
    if not any(STOPPED.match(line) for line in cuts[0]):
        return cuts, None
    return cuts, probe(program, replay, stored, stem + ".wider.txt", ["--fuzzy", WIDER_FUZZY])


def probe_bodies(program, work):
    """The pairs of bodies the work folder's import wrote, probed. False
    when no import wrote its output there."""
    output = os.path.join(work, OUTPUT)
    if not os.path.exists(output):
        print(f"{SKIP} (no import's output in {work}: the design was not there)")
        return False
    with open(output, encoding="utf-8", errors="replace") as f:
        out = f.read()
    # The pairs this import wrote, by the trace's lines that name them
    # (mitcad#5868): the folder keeps the pairs of earlier runs, among them
    # those named by the file's body alone before mitcad#5505, which every
    # run probed again beside the same pairs' new names (the plate's two
    # 30 s probes twice: the probe's step from about 200 s to over 300 s).
    stems = []
    for line in out.splitlines():
        found = WRITTEN.match(line)
        if found and found.group(1) not in stems:
            stems.append(found.group(1))
    if not stems:
        print(f"note {DESIGN}: no final bodies written")
    with concurrent.futures.ThreadPoolExecutor(max_workers=AT_ONCE) as pool:
        runs = []
        for name in stems:
            stem = os.path.join(work, "final", name)
            replay = stem + ".replay.0.bin"
            stored = stem + ".file.0.bin"
            if not os.path.exists(replay) or not os.path.exists(stored):
                print(f"note {name}: named in the trace, its files not found")
                continue
            runs.append((name,
                         pool.submit(probe_cuts, program, replay, stored, stem),
                         pool.submit(probe, program, replay, stored, stem + ".pairs.txt",
                                     ["--no-cuts", "--pairs", "--edges"])))
        for name, cuts, pairs in runs:
            (lines, ending), wider = cuts.result()
            print(f"note {name} (a: the replay's body, b: the file's): the probe's {len(lines)} lines, {ending}")
            for line in lines:
                print(f"note {name}: {line}")
            lines, ending = pairs.result()
            print(f"note {name}, its face and edge pairs: the probe's {len(lines)} lines, {ending}")
            for line in lines:
                print(f"note {name}: {line}")
            if wider is None:
                continue
            lines, ending = wider
            print(f"note {name} with fuzzy {WIDER_FUZZY} mm: the probe's {len(lines)} lines, {ending}")
            for line in lines:
                print(f"note {name} fuzzy {WIDER_FUZZY}: {line}")
    return True


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli")
    parser.add_argument("--probe")
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", choices=("import", "probe"))
    options = parser.parse_args()
    if options.part != "probe" and not options.cli:
        parser.error("the import needs --cli")
    if options.part != "import" and not options.probe:
        parser.error("the probes need --probe")
    work = os.path.abspath(options.work)
    if options.part != "probe" and not import_bodies(options.cli, work):
        return 0
    if options.part != "import" and not probe_bodies(options.probe, work):
        return 0
    print("ok   a probe: its figures above, nothing checked")
    return 0


if __name__ == "__main__":
    sys.exit(main())
