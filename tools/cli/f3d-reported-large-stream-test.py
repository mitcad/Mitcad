# SPDX-License-Identifier: MIT
"""The reported .f3z package whose design segment's BulkStream passes
256 MiB (mitcad#5136, MitCad Cloud report #1972; never committed).

The package is in the report's zip in `cloud-1972/` under
MITCAD_MITCAD_REPORTED, found by the zip's content id (the first 8 hex
digits of its SHA-256; by the note beside it, else by hashing the folder's
zips), and unpacked into the work folder. Its top design's
`FusionAssetName[Active]/Design1/BulkStream.dat` declares 269069645 bytes,
more than the zip reader's default entry limit (256 MiB). Before mitcad#5136
both the import and the listing of the documents the design refers to
stopped at that limit, and nothing came in.

The checks, without replaying the design (a large reported design imported
whole is no ctest, mitcad#2845):

- the package is the reported case: one of its documents has a design
  stream declaring more than 256 MiB and at most the large limit (4 GiB);
- `mitcad-cli import-f3d --count-items` reads the design's streams and the
  documents it refers to (the import's own reading, `decode_streams` and
  `referenced_documents`): it succeeds, with no zip-limit error, and counts
  the design's timeline items;
- with the application given (`--app`), its import worker lists the
  documents the design refers to (`--import-worker --list-references`, the
  application's step before an import): it succeeds and writes the
  listing, with no zip-limit error.

Each run prints its time and, where the platform tells it, the peak memory
of the processes run so far (`note peak memory`), so a check's log shows
what reading a 269 MB stream costs.

`--full-import` also imports the package with its timeline (`--time-limit
600`, the items after that taking the file's bodies) and checks that it
finishes with no zip-limit error; a diagnosis run, not the ctest's.

Skipped when the folder or the zip is not there.

  python3 f3d-reported-large-stream-test.py --cli <mitcad-cli> --work <folder>
          [--app <mitcad>] [--full-import]
"""

import argparse
import hashlib
import io
import json
import os
import subprocess
import sys
import time
import zipfile

FOLDER = "cloud-1972"
ARCHIVE = "72ec5d1b"  # the report's zip
SKIP = "f3d reported large stream: skipped"
DEFAULT_LIMIT = 256 * 1024 * 1024  # the zip reader's DEFAULT_ENTRY_LIMIT
LARGE_LIMIT = 4 * 1024 * 1024 * 1024  # its LARGE_ENTRY_LIMIT
DESIGN_SEGMENTS = ("Design1", "FusionDesignSegmentType1")
# The zip reader's refusal of an entry over its limit (core/zip).
LIMIT_ERROR = "more than the limit of"


def fail(message):
    print(f"FAIL {message}")
    sys.exit(1)


def content_id(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()[:8]


def report_zip():
    """The report's zip, or None after the skip line."""
    reported = os.environ.get("MITCAD_MITCAD_REPORTED", "")
    folder = os.path.join(reported, FOLDER)
    if not reported or not os.path.isdir(folder):
        print(f"{SKIP} (MITCAD_MITCAD_REPORTED/{FOLDER} is not there)")
        return None
    zips = sorted(os.path.join(folder, n) for n in os.listdir(folder) if n.lower().endswith(".zip"))
    for path in zips:
        try:
            with open(path + ".md", encoding="utf-8") as f:
                if f"SHA-256 {ARCHIVE}" in f.read():
                    return path
        except OSError:
            pass
    for path in zips:
        if content_id(path) == ARCHIVE:
            return path
    print(f"{SKIP} (no zip {ARCHIVE} in {folder})")
    return None


def unpack(archive, work):
    """The package (the zip's one .f3z) written into `work`."""
    with zipfile.ZipFile(archive) as z:
        packages = [i for i in z.infolist() if i.filename.lower().endswith(".f3z")]
        if len(packages) != 1:
            fail(f"{len(packages)} .f3z packages in the report's zip, one expected")
        package = os.path.join(work, "reported.f3z")
        with z.open(packages[0]) as source, open(package, "wb") as out:
            for chunk in iter(lambda: source.read(1 << 20), b""):
                out.write(chunk)
    print(f"the package {os.path.basename(packages[0].filename)} ({content_id(package)}) "
          f"from {FOLDER}/")
    return package


def large_streams(package):
    """(document, entry, declared size) of every design segment stream of
    the package's documents that declares more than the default limit."""
    found = []
    with zipfile.ZipFile(package) as z:
        for info in z.infolist():
            if not info.filename.lower().endswith(".f3d") or "/" in info.filename:
                continue
            with zipfile.ZipFile(io.BytesIO(z.read(info))) as doc:
                for entry in doc.infolist():
                    parts = entry.filename.split("/")
                    if (len(parts) == 3 and parts[0].startswith("FusionAssetName")
                            and parts[1] in DESIGN_SEGMENTS
                            and parts[2] in ("BulkStream.dat", "MetaStream.dat")
                            and entry.file_size > DEFAULT_LIMIT):
                        found.append((info.filename[:-4], entry.filename, entry.file_size))
    return found


def peak_memory():
    """The peak memory (MiB) of the largest process run so far, where the
    platform tells it."""
    try:
        import resource
    except ImportError:
        return None
    peak = resource.getrusage(resource.RUSAGE_CHILDREN).ru_maxrss
    # (Kilobytes on Linux, bytes on macOS.)
    return peak / (1024.0 * 1024.0) if sys.platform == "darwin" else peak / 1024.0


def run(case, arguments):
    started = time.monotonic()
    done = subprocess.run(arguments, capture_output=True, text=True, encoding="utf-8",
                          errors="replace")
    peak = peak_memory()
    print(f"time {case}: {time.monotonic() - started:.1f} s"
          + (f"; note peak memory so far: {peak:.0f} MiB" if peak is not None else ""))
    out = (done.stdout or "") + (done.stderr or "")
    if LIMIT_ERROR in out:
        fail(f"{case}: an entry is refused at the zip reader's limit:\n{out[-4000:]}")
    return done, out


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--app")
    parser.add_argument("--full-import", action="store_true")
    options = parser.parse_args()
    archive = report_zip()
    if archive is None:
        return 0
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)
    package = unpack(archive, work)

    streams = large_streams(package)
    for document, entry, size in streams:
        print(f"note {document}: {entry} declares {size} bytes")
    if not streams:
        fail("no design stream of the package declares more than 256 MiB: not the reported case")
    over = [s for s in streams if s[2] > LARGE_LIMIT]
    if over:
        fail(f"design streams over the large limit: {over}")

    # The import's reading of the design and of the documents it refers to.
    done, out = run("count items", [options.cli, "import-f3d", package, "--count-items"])
    if done.returncode != 0:
        fail(f"the item count failed ({done.returncode}):\n{out[-4000:]}")
    counted = json.loads(done.stdout[done.stdout.index("{"):])
    designs = counted.get("designs") or []
    print(f"note the items counted: {counted.get('items')} in {len(designs)} designs: "
          + ", ".join(f"{d.get('design')} {d.get('items')}" for d in designs))
    if not designs or not designs[0].get("items"):
        fail(f"the design's timeline items are not counted: {counted}")

    # The application's listing of the documents the design refers to.
    if options.app:
        listing = os.path.join(work, "listing.json")
        with open(listing, "w", encoding="utf-8") as f:
            f.write("")
        done, out = run("list references", [options.app, "--import-worker", package,
                                            "--list-references", "--result", listing])
        if done.returncode != 0:
            fail(f"listing the references failed ({done.returncode}):\n{out[-4000:]}")
        with open(listing, encoding="utf-8") as f:
            listed = json.load(f)
        documents = listed.get("documents")
        if not isinstance(documents, list):
            fail(f"the listing has no documents: {listed}")
        missing = [d.get("name") or d.get("document") for d in documents
                   if not isinstance(d.get("file"), str)]
        print(f"note the documents referred to: {len(documents)} listed, {len(missing)} not found"
              + (f" ({', '.join(str(m) for m in missing)})" if missing else ""))

    if options.full_import:
        report_path = os.path.join(work, "report.json")
        done, out = run("import", [options.cli, "import-f3d", package, "--report", report_path,
                                   "--time-limit", "600", "--hang-limit", "600"])
        with open(os.path.join(work, "import-output.txt"), "w", encoding="utf-8") as f:
            f.write(out)
        if done.returncode != 0:
            fail(f"the import failed ({done.returncode}):\n{out[-4000:]}")
        with open(report_path, encoding="utf-8") as f:
            report = json.load(f)
        for design in report.get("designs", []):
            outcomes = {}
            for item in design.get("items", []):
                outcomes[item.get("outcome")] = outcomes.get(item.get("outcome"), 0) + 1
            references = design.get("references") or []
            print(f"note {design.get('design') or design.get('file')}: items {outcomes}; "
                  f"documents referred to: {len(references)}")

    print("ok   the design's streams over 256 MiB are read: the items counted"
          + (", the references listed" if options.app else "")
          + (", the design imported" if options.full_import else "")
          + ", with no zip-limit error")
    return 0


if __name__ == "__main__":
    sys.exit(main())
