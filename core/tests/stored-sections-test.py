#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Counts the sections of stored designs that meet a pair of faces OCCT
could not intersect, and those refused for it (mitcad#6330).

    stored-sections-test.py --test <test_core_bridge> --designs f3d|reported
                            --work <folder> [--part K --parts N] [--list]

`f3d`: every .f3d and .f3z under MITCAD_F3D_CORPUS, at most BODIES of the
bodies stored in each. `reported`: a fixed part of the .mitcad designs under
MITCAD_MITCAD_REPORTED, those in its archives too: the ones of at most
MOST_BYTES and MOST_FEATURES features, dealt out by their content ids, at
most BODIES of the bodies each computes. A child process per design
(`test_core_bridge stored_sections`, test_stored_sections.cpp) sections them
and says of every refused section whether it was right, from the body's
triangles; several run at once (MITCAD_CORPUS_JOBS, else 4).

Prints the sections with a failed pair of faces, a line each, and the count,
which is also written to <work>/count.json. A design is named by its content
id only (the first 8 hex digits of its SHA-256). A design that cannot be
opened, or is not done within its time, is counted and fails nothing: the
sections are what is looked at. Fails when a section that is right is
refused, when a refused one could not be judged, when the program refuses
other sections than those counted, or when nothing was sectioned.
"""

import argparse
import hashlib
import io
import json
import os
import re
import subprocess
import sys
import tarfile
import time
import zipfile
from concurrent.futures import ThreadPoolExecutor

BODIES = 6
MOST_BYTES = 1_000_000
MOST_FEATURES = 40
DESIGN_SECONDS = 25.0  # of one design
RUN_SECONDS = 75.0  # after which no design is started or goes on

SECTION = re.compile(r"^section (\S+ \S+) (made|touches|refused|other)(?: (right|lacking|open))?(?:: (.*))?$")
KINDS = ("made", "touches", "refused right", "refused lacking", "refused open", "other")


def content_id(data):
    return hashlib.sha256(data).hexdigest()[:8]


def f3d_designs(folder):
    """(content id, size, path) of each file, once each."""
    found = {}
    for root, _, names in os.walk(folder):
        for name in names:
            if name.lower().endswith((".f3d", ".f3z")):
                path = os.path.join(root, name)
                with open(path, "rb") as f:
                    data = f.read()
                found.setdefault(content_id(data), (len(data), path))
    return [(found_id, size, path) for found_id, (size, path) in sorted(found.items())]


def reported_data(folder):
    """The contents of every .mitcad of at most MOST_BYTES, also in the
    .zip and .tar.gz archives (macOS' resource forks there left out)."""

    def wanted(name, size):
        return (name.lower().endswith(".mitcad") and size <= MOST_BYTES and not name.startswith("__MACOSX/")
                and not os.path.basename(name).startswith("._"))

    for root, folders, names in os.walk(folder):
        folders.sort()
        for name in sorted(names):
            path = os.path.join(root, name)
            lower = name.lower()
            try:
                if wanted(name, os.path.getsize(path)):
                    with open(path, "rb") as f:
                        yield f.read()
                elif lower.endswith(".zip"):
                    with zipfile.ZipFile(path) as z:
                        for info in z.infolist():
                            if wanted(info.filename, info.file_size):
                                yield z.read(info)
                elif lower.endswith((".tar.gz", ".tgz")):
                    with tarfile.open(path, "r:gz") as t:
                        for member in t:
                            if member.isfile() and wanted(member.name, member.size):
                                yield t.extractfile(member).read()
            except (OSError, zipfile.BadZipFile, tarfile.TarError, RuntimeError, NotImplementedError):
                # A damaged or locked archive holds no design to read here.
                continue


def reported_designs(folder, part, parts):
    """(content id, size, contents) of the part's designs, once each."""
    found = {}
    for data in reported_data(folder):
        found_id = content_id(data)
        if found_id in found or int(found_id, 16) % parts != part - 1:
            continue
        try:
            design = json.loads(data.decode("utf-8"))
        except (UnicodeDecodeError, ValueError):
            continue
        features = design.get("features") if isinstance(design, dict) else None
        if isinstance(features, list) and 0 < len(features) <= MOST_FEATURES:
            found[found_id] = data
    return [(found_id, len(data), data) for found_id, data in sorted(found.items())]


def run_design(arguments, kind, design, ends):
    """One design in a child process: its content id, how it ended, its
    lines and its seconds."""
    found_id, _, source = design
    log = os.path.join(arguments.work, f"{found_id}.log")
    started = time.monotonic()
    allowed = min(DESIGN_SECONDS, ends - started)
    if allowed <= 1.0:
        return found_id, "not started", [], 0.0
    if kind == "f3d":
        path = source
    else:
        path = os.path.join(arguments.work, f"{found_id}.mitcad")
        with open(path, "wb") as f:
            f.write(source)
    command = [arguments.test, "stored_sections", "f3d" if kind == "f3d" else "design", path, str(BODIES)]
    with open(log, "wb") as out:
        try:
            status = subprocess.run(command, stdout=out, stderr=subprocess.STDOUT, timeout=allowed, check=False).returncode
        except subprocess.TimeoutExpired:
            status = None
    with open(log, encoding="utf-8", errors="replace") as f:
        # (A message may name the file it could not read.)
        text = f.read().replace(path, found_id).replace(os.path.basename(path), found_id)
    ended = {0: "done", 1: "check failed", 3: "not opened", None: "out of time"}.get(status, f"ended by {status}")
    return found_id, ended, text.splitlines(), time.monotonic() - started


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--test", required=True)
    parser.add_argument("--designs", required=True, choices=("f3d", "reported"))
    parser.add_argument("--work", required=True)
    parser.add_argument("--part", type=int, default=1)
    parser.add_argument("--parts", type=int, default=1)
    parser.add_argument("--list", action="store_true", help="only say how many designs there are")
    arguments = parser.parse_args()
    if isinstance(sys.stdout, io.TextIOWrapper):
        sys.stdout.reconfigure(encoding="utf-8", errors="replace")

    variable = "MITCAD_F3D_CORPUS" if arguments.designs == "f3d" else "MITCAD_MITCAD_REPORTED"
    folder = os.environ.get(variable, "")
    if not folder or not os.path.isdir(folder):
        print(f"stored sections: skipped ({variable} is not a folder)")
        return 0
    if arguments.designs == "f3d":
        designs = f3d_designs(folder)
    else:
        designs = reported_designs(folder, arguments.part, arguments.parts)
    if not designs:
        print(f"stored sections: skipped (no designs under {variable})")
        return 0
    if arguments.list:
        print(f"{len(designs)} designs, {sum(d[1] for d in designs)} bytes")
        return 0

    os.makedirs(arguments.work, exist_ok=True)
    try:
        jobs = max(1, int(os.environ.get("MITCAD_CORPUS_JOBS", "4")))
    except ValueError:
        jobs = 4
    ends = time.monotonic() + RUN_SECONDS
    designs.sort(key=lambda design: -design[1])
    with ThreadPoolExecutor(max_workers=jobs) as pool:
        results = list(pool.map(lambda design: run_design(arguments, arguments.designs, design, ends), designs))

    counts = dict.fromkeys(KINDS, 0)
    endings = {}
    sectioned = 0
    faults = []
    for found_id, ended, lines, seconds in sorted(results):
        endings[ended] = endings.get(ended, 0) + 1
        sections = 0
        for line in lines:
            match = SECTION.match(line)
            if not match:
                if line.startswith(("check failed", "test_stored_sections.cpp")):
                    faults.append(f"{found_id}: {line}")
                continue
            sections += 1
            kind = match.group(2) if match.group(3) is None else f"{match.group(2)} {match.group(3)}"
            if kind == "refused":
                kind = "refused open"
            counts[kind] += 1
            if kind != "made":
                print(f"{found_id} {line}")
            if kind in ("refused right", "refused open"):
                faults.append(f"{found_id}: {match.group(1)}: a section is refused that "
                              f"{'is right' if kind == 'refused right' else 'could not be judged'}")
        sectioned += 1 if sections else 0
        if ended == "check failed" and not any(fault.startswith(found_id) for fault in faults):
            faults.append(f"{found_id}: a check failed")
        if ended not in ("done", "check failed"):
            print(f"{found_id} {ended} after {seconds:.1f} s, {sections} sections: {lines[-1] if lines else 'no output'}")

    total = sum(counts.values())
    refused = counts["refused right"] + counts["refused lacking"] + counts["refused open"]
    where = arguments.designs if arguments.parts == 1 else f"{arguments.designs}, part {arguments.part} of {arguments.parts}"
    print(f"stored sections ({where}): {len(designs)} designs, {sectioned} of them sectioned ("
          + ", ".join(f"{name} {count}" for name, count in sorted(endings.items())) + ")")
    print(f"sections made: {total}; with a failed pair that only touches: {counts['touches']}; refused for a lost "
          f"crossing: {refused} (right without the refusal {counts['refused right']}, lacking something "
          f"{counts['refused lacking']}, not to be judged {counts['refused open']}); failed otherwise: {counts['other']}")
    with open(os.path.join(arguments.work, "count.json"), "w", encoding="utf-8") as f:
        json.dump({"designs": len(designs), "sectioned": sectioned, "ended": endings, "sections": total,
                   "counts": counts}, f, indent=1)
    if total == 0:
        faults.append("no section was made")
    for fault in faults:
        print(f"FAIL: {fault}")
    return 1 if faults else 0


if __name__ == "__main__":
    sys.exit(main())
