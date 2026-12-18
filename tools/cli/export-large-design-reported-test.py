# SPDX-License-Identifier: MIT
"""Mesh exports of the reporter's design of about 10,000 bodies (mitcad#5116,
cloud report #1971; never committed), whose 3MF export ended the
application.

The reporter's archive is in `cloud-1971/` under MITCAD_MITCAD_REPORTED
(content id `e5f5b174`, the first 8 hex digits of its SHA-256), holding the
design (content id `435a9879`), which is read out of the archive into the
work folder. Each export runs in a `mitcad-cli run` of its own on the
design, as Export… sends it for the visible bodies: 3MF with the default
refinement, the coarse and the fine one, on the print bed (centred and
dropped), for a slicer (centred), and binary STL; a run that only opens the
design comes first, for the memory the design itself takes.

Each export must finish: its run ends without an error and the file is
there, a 3MF file an archive whose model reads back whole, an STL file as
long as its triangles say. For each run the test prints the export's own
time (`--timings`), the run's peak memory (where the system tells a
finished process's), the triangles (3MF: each body's mesh once, from the
export's answer; STL: every placed copy, from the file) and the file's size.

Skipped when the folder or the archive is not there.

  python3 export-large-design-reported-test.py --cli <mitcad-cli> --work <folder> [--only NAME ...]
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys
import threading
import time
import zipfile

import test_time_scale

FOLDER = "cloud-1971"
ARCHIVE = "e5f5b174"  # the report's archive
DESIGN = "435a9879"  # the design in it
SKIP = "export large design reported: skipped"
TIMEOUT = test_time_scale.limit(1500)  # seconds for one run: opening the design and one export

# (name, the export command's options beyond its path); None: open only.
RUNS = [
    ("open", None),
    ("3mf", {"format": "3mf", "visible": True, "refinement": "medium"}),
    ("3mf-coarse", {"format": "3mf", "visible": True, "refinement": "low"}),
    ("3mf-fine", {"format": "3mf", "visible": True, "refinement": "high"}),
    ("3mf-on-bed", {"format": "3mf", "visible": True, "refinement": "medium",
                    "on_bed": True, "center": True, "drop": True}),
    ("3mf-slicer", {"format": "3mf", "visible": True, "refinement": "medium",
                    "dialect": "bambu_studio", "center": True}),
    ("stl", {"format": "stl", "visible": True, "refinement": "medium", "ascii": False}),
]


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def find_design():
    """The design's bytes from the report's archive; None to skip."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    for name in sorted(os.listdir(folder)):
        path = os.path.join(folder, name)
        if not os.path.isfile(path):
            continue
        with open(path, "rb") as f:
            data = f.read()
        if name.endswith(".mitcad") and content_id(data) == DESIGN:
            return data
        if name.endswith(".zip") and content_id(data) == ARCHIVE:
            # Only the design is read out of the archive: nothing is
            # unpacked by the names it gives.
            with zipfile.ZipFile(path) as archive:
                for member in archive.namelist():
                    if member.endswith(".mitcad"):
                        inner = archive.read(member)
                        if content_id(inner) == DESIGN:
                            return inner
    print(f"{SKIP} (no design {DESIGN} in {folder})")
    return None


def run(command, log_path):
    """Runs `command` with its output to `log_path`: (exit code, seconds,
    peak memory in bytes or None, whether it ran out of time)."""
    started = time.monotonic()
    with open(log_path, "wb") as log:
        process = subprocess.Popen(command, stdout=log, stderr=subprocess.STDOUT)
        late = threading.Event()

        def stop():
            late.set()
            process.kill()

        timer = threading.Timer(TIMEOUT, stop)
        timer.start()
        peak = None
        try:
            if hasattr(os, "wait4"):
                _, status, usage = os.wait4(process.pid, 0)
                code = os.waitstatus_to_exitcode(status)
                # Kilobytes on Linux, bytes on macOS.
                peak = usage.ru_maxrss * (1 if sys.platform == "darwin" else 1024)
                process.returncode = code
            else:
                code = process.wait()
        finally:
            timer.cancel()
    return code, time.monotonic() - started, peak, late.is_set()


def tail(path, lines=40):
    with open(path, "rb") as f:
        text = f.read().decode("utf-8", "replace")
    return "\n".join(text.splitlines()[-lines:])


def mib(size):
    return "-" if size is None else f"{size / (1 << 20):.0f} MiB"


def check_3mf(path):
    """None when the 3MF file is an archive whose model reads back whole,
    else what is wrong."""
    try:
        with zipfile.ZipFile(path) as archive:
            names = archive.namelist()
            model = next((n for n in names if n.lower().endswith(".model")), None)
            if model is None:
                return "the archive holds no model"
            broken = archive.testzip()
            if broken is not None:
                return f"{broken} does not read back (CRC)"
    except (zipfile.BadZipFile, OSError) as e:
        return f"not an archive: {e}"
    return None


def stl_triangles(path):
    """The triangles of a binary STL file, or what is wrong with it."""
    size = os.path.getsize(path)
    with open(path, "rb") as f:
        head = f.read(84)
    if len(head) < 84:
        return None, "shorter than its header"
    count = int.from_bytes(head[80:84], "little")
    if size != 84 + 50 * count:
        return count, f"{size} bytes for {count} triangles"
    return count, None


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--only", nargs="*", help="the runs to make (all by default)")
    args = parser.parse_args()

    data = find_design()
    if data is None:
        return 0
    os.makedirs(args.work, exist_ok=True)
    design = os.path.join(args.work, "design.mitcad")
    with open(design, "wb") as f:
        f.write(data)

    rows = []
    failures = []
    for name, options in RUNS:
        if args.only and name not in args.only:
            continue
        script = os.path.join(args.work, f"{name}.json")
        answers = os.path.join(args.work, f"{name}-answers.json")
        log = os.path.join(args.work, f"{name}.log")
        out = None
        steps = []
        if options is not None:
            out = os.path.join(args.work, f"{name}.{options['format']}")
            steps.append(dict({"cmd": "export", "path": out}, **options))
        with open(script, "w", encoding="utf-8") as f:
            json.dump(steps, f)
        for stale in (answers, out):
            if stale and os.path.exists(stale):
                # A run before this one: overwritten, so that a file left
                # by it does not pass for this run's.
                with open(stale, "wb"):
                    pass
        code, seconds, peak, late = run(
            [args.cli, "run", script, "--open", design, "--timings", "--answers", answers], log)
        row = {"run": name, "seconds": seconds, "peak": peak, "export": None,
               "triangles": None, "bodies": None, "size": None}
        rows.append(row)
        if late:
            failures.append(f"{name}: did not finish within {TIMEOUT} s\n{tail(log)}")
            continue
        if code != 0:
            failures.append(f"{name}: ended with {code}\n{tail(log)}")
            continue
        with open(log, "rb") as f:
            text = f.read().decode("utf-8", "replace")
        timed = re.search(r"Timing steps\[0\] export: ([0-9.]+) ms", text)
        if timed:
            row["export"] = float(timed.group(1)) / 1000.0
        if out is None:
            continue
        if not os.path.isfile(out) or os.path.getsize(out) == 0:
            failures.append(f"{name}: no file was written\n{tail(log)}")
            continue
        row["size"] = os.path.getsize(out)
        try:
            with open(answers, encoding="utf-8") as f:
                answer = json.load(f)[0] or {}
        except (OSError, ValueError, IndexError) as e:
            failures.append(f"{name}: no answer of the export ({e})")
            continue
        if options["format"] == "3mf":
            meshes = answer.get("meshes") or []
            row["bodies"] = len(meshes)
            row["triangles"] = sum(m.get("triangles", 0) for m in meshes)
            wrong = check_3mf(out)
            if wrong:
                failures.append(f"{name}: {wrong}")
        else:
            row["bodies"] = len(answer.get("bodies") or [])
            row["triangles"], wrong = stl_triangles(out)
            if wrong:
                failures.append(f"{name}: {wrong}")

    print(f"{'run':<12} {'export':>10} {'run time':>10} {'peak memory':>12} "
          f"{'bodies':>7} {'triangles':>12} {'file':>10}")
    for row in rows:
        export = "-" if row["export"] is None else f"{row['export']:.1f} s"
        bodies = "-" if row["bodies"] is None else str(row["bodies"])
        triangles = "-" if row["triangles"] is None else str(row["triangles"])
        print(f"{row['run']:<12} {export:>10} {row['seconds']:>8.1f} s {mib(row['peak']):>12} "
              f"{bodies:>7} {triangles:>12} {mib(row['size']):>10}")
    print("(3MF triangles: each body's mesh once; STL: every placed copy; "
          "peak memory: the whole run's, the design's own in the open run)")
    if failures:
        for failure in failures:
            print(f"FAIL: {failure}")
        return 1
    print("ok   every export of the design finished")
    return 0


if __name__ == "__main__":
    sys.exit(main())
