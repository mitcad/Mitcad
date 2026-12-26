# SPDX-License-Identifier: MIT
"""A package's import report lists the items of its linked documents one by
one (mitcad#3690; never committed).

The smaller of the corpus's `.f3z` packages (an assembly whose top design
places the components of the three documents packed with it), found by its
content id (the first 8 hex digits of its SHA-256) under MITCAD_F3D_CORPUS,
is imported with its JSON report (`mitcad-cli import-f3d --report`). The top
design has few items of its own; each linked document's own import is in
its entry of `references` (the design itself is imported up to its last
insert only, `--last-item`, which leaves the linked documents whole: its
later items, a fillet of a minute among them, are read by no check):

- every linked document (and every document those refer to in turn) whose
  import counts items lists them in `item_notes`, as many as `items`
  counts and of the same outcomes, in its timeline's order, each with its
  index, name, kind (`type`) and outcome;
- every item that came in partly or as stored bodies says why: its `note`
  and the note in plain words (`note_message`); the document's
  `fallbacks` name only items listed as fallbacks;
- the text report names each partial item under its document's line
  (`partial: <name>: <why>`), one line per partial item listed.

With --reported (mitcad#3736), the reported assembly package of
cli.f3d_reported_package (found by its content id under MITCAD_F3D_REPORTED,
else the `f3d-reported` folder beside MITCAD_F3D_CORPUS) instead: one of its
documents, an assembly of four documents (two of them assemblies of their
own) whose joints and positions came in partly, imported alone with the
documents it refers to (`--design`, by its label in the package, a few
seconds). The same checks, and the reported package's exact counts: the
document's own items and each linked document's items by outcome, each
partial item's index and kind, and each partial item's cause in plain
words (`note_message`: no exponents, no radians, no occurrence names).
These are the counts the import gives now; a fix that brings a joint in
fully changes them, and its change updates REPORTED_* below.

Skipped when the corpus or the package is not there.

  python3 f3d-package-item-notes-test.py [--reported] --cli <mitcad-cli> --work <folder>
"""

import argparse
import hashlib
import json
import os
import re
import subprocess
import sys

PACKAGE = "2d12d69c"  # the smaller corpus package (three linked documents)
LAST_INSERT = 5  # its top design's last item that places a document
LINKED_ITEMS = [1, 2, 35]  # its linked documents' items, by their counts
SKIP = "f3d package item notes: skipped"
OUTCOMES = ("parametric", "partial", "fallback", "skipped")

# --reported: the reported package, its document and what its report says.
REPORTED_PACKAGE = "07f2d948"
REPORTED_DESIGN = "5ea40a68"
# The document's own items by outcome, and its partial items (index, kind).
# (Since mitcad#4025 the first captured position's position of a grounded
# occurrence is read where the file has the occurrences above it there,
# which puts it where the grounded occurrence is: nothing left out.)
REPORTED_OWN = ({"parametric": 8, "skipped": 5}, [])
# Each linked document's items by outcome and its partial items (index,
# kind), every document it refers to at any depth, in no particular order.
REPORTED_LINKED = sorted([
    ({"parametric": 2, "partial": 1, "skipped": 2}, [(4, "Joint")]),
    ({"parametric": 14}, []),
    ({"parametric": 1}, []),
    ({"parametric": 1}, []),
    ({"parametric": 2, "partial": 4, "skipped": 4}, [(1, "Joint"), (4, "Joint"), (7, "Joint"),
                                                     (9, "Joint")]),
    ({"parametric": 1}, []),
    ({"parametric": 1}, []),
    ({"parametric": 7}, []),
    ({"parametric": 2}, []),
], key=lambda d: json.dumps(d, sort_keys=True))
# What the plain words of a cause must not carry.
NOT_PLAIN = re.compile(r"\d[eE][-+]?\d+ mm|\d rad\b|\b[kc]\d+\b")


def content_id(path):
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()[:8]


def find(root, suffix, wanted):
    for here, _, files in os.walk(root):
        for name in sorted(files):
            if name.lower().endswith(suffix):
                path = os.path.join(here, name)
                if content_id(path) == wanted:
                    return path
    return None


def entries(references):
    """Every entry of `references`, depth first, with the documents each
    refers to in turn (as the text report prints them)."""
    for entry in references:
        yield entry
        yield from entries(entry.get("references", []))


def check_entry(entry, failures):
    """The entry's items against its counts; returns its partial items."""
    title = entry.get("name") or entry.get("document")
    counts = entry.get("items") or {}
    notes = entry.get("item_notes") or []
    if sum(counts.values()) != len(notes):
        failures.append(f"{title}: {len(notes)} items listed against {sum(counts.values())} "
                        f"counted ({json.dumps(counts, sort_keys=True)})")
    listed = {}
    for item in notes:
        listed[item.get("outcome")] = listed.get(item.get("outcome"), 0) + 1
    if {k: v for k, v in counts.items() if v} != listed:
        failures.append(f"{title}: items listed by outcome {json.dumps(listed, sort_keys=True)} "
                        f"against {json.dumps(counts, sort_keys=True)} counted")
    last = None
    partial = []
    fallbacks = set()
    for item in notes:
        index, name = item.get("index"), item.get("name")
        if not isinstance(index, int) or not isinstance(name, str) or not name:
            failures.append(f"{title}: an item without its index or name: {item}")
            continue
        if not isinstance(item.get("type"), str) or not item.get("type"):
            failures.append(f"{title}: item {index} {name} has no kind")
        if item.get("outcome") not in OUTCOMES:
            failures.append(f"{title}: item {index} {name}: outcome {item.get('outcome')}")
        if last is not None and index <= last:
            failures.append(f"{title}: item {index} {name} listed after item {last}")
        last = index
        if item.get("outcome") in ("partial", "fallback"):
            if not item.get("note") or not item.get("note_message"):
                failures.append(f"{title}: item {index} {name} is {item.get('outcome')} "
                                f"without its cause: {item}")
        if item.get("note") and not item.get("note_message"):
            failures.append(f"{title}: item {index} {name}: a note without its plain words")
        if item.get("outcome") == "partial":
            partial.append(item)
        if item.get("outcome") == "fallback":
            fallbacks.add(name)
    for fallback in entry.get("fallbacks", []):
        name = str(fallback).split(":", 1)[0]
        if name not in fallbacks:
            failures.append(f"{title}: fallback {fallback} is not listed as a fallback item")
    return partial


def reported_folder():
    """The reported designs' folder: MITCAD_F3D_REPORTED, else the
    `f3d-reported` folder beside MITCAD_F3D_CORPUS."""
    reported = os.environ.get("MITCAD_F3D_REPORTED", "")
    if reported:
        return reported
    corpus = os.environ.get("MITCAD_F3D_CORPUS", "")
    if not corpus:
        return ""
    return os.path.join(os.path.dirname(os.path.abspath(corpus)), "f3d-reported")


def outcomes(items):
    counts = {}
    for item in items:
        counts[item.get("outcome")] = counts.get(item.get("outcome"), 0) + 1
    return counts


def partial_of(items):
    return [(i.get("index"), i.get("type")) for i in items if i.get("outcome") == "partial"]


def check_reported(design, references, failures):
    """The reported package's document against its exact counts, and the
    plain words of each partial item's cause."""
    own = design.get("items", [])
    if (outcomes(own), partial_of(own)) != (REPORTED_OWN[0], REPORTED_OWN[1]):
        failures.append(f"the document's own items: {outcomes(own)}, partial {partial_of(own)}; "
                        f"expected {REPORTED_OWN[0]}, partial {REPORTED_OWN[1]}")
    linked = sorted([(entry.get("items") or {}, partial_of(entry.get("item_notes") or []))
                     for entry in entries(references)],
                    key=lambda d: json.dumps(d, sort_keys=True))
    # JSON turns the (index, kind) pairs into lists.
    expected = json.loads(json.dumps(REPORTED_LINKED))
    if json.loads(json.dumps(linked)) != expected:
        failures.append(f"the linked documents' items: {json.dumps(linked)}; "
                        f"expected {json.dumps(expected)}")
    causes = [i for i in own if i.get("outcome") == "partial"]
    for entry in entries(references):
        causes += [i for i in entry.get("item_notes") or [] if i.get("outcome") == "partial"]
    for item in causes:
        words = item.get("note_message") or ""
        if NOT_PLAIN.search(words):
            failures.append(f"item {item.get('index')} {item.get('name')}: its cause is not in "
                            f"plain words: {words}")
        if "it moves " in words and "it moves one of its occurrences by " not in words:
            failures.append(f"item {item.get('index')} {item.get('name')}: its cause names the "
                            f"occurrence: {words}")


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    parser.add_argument("--reported", action="store_true",
                        help="a document of the reported package, with its exact counts")
    options = parser.parse_args()
    if options.reported:
        root = reported_folder()
        if not root or not os.path.isdir(root):
            print(f"{SKIP} (MITCAD_F3D_REPORTED is not set and no f3d-reported folder is beside "
                  f"MITCAD_F3D_CORPUS)")
            return 0
        package = find(root, ".f3z", REPORTED_PACKAGE)
        if package is None:
            print(f"{SKIP} (no package {REPORTED_PACKAGE} under {root})")
            return 0
        design_args = ["--design", REPORTED_DESIGN]
    else:
        corpus = os.environ.get("MITCAD_F3D_CORPUS", "")
        if not corpus or not os.path.isdir(corpus):
            print(f"{SKIP} (MITCAD_F3D_CORPUS is not set)")
            return 0
        package = find(corpus, ".f3z", PACKAGE)
        if package is None:
            print(f"{SKIP} (no package {PACKAGE} under MITCAD_F3D_CORPUS)")
            return 0
        design_args = ["--last-item", str(LAST_INSERT)]
    work = os.path.abspath(options.work)
    os.makedirs(work, exist_ok=True)

    report_path = os.path.join(work, "report.json")
    done = subprocess.run([options.cli, "import-f3d", package, *design_args,
                           "--report", report_path, "--hang-limit", "600"],
                          capture_output=True, text=True, encoding="utf-8", errors="replace")
    out = (done.stdout or "") + (done.stderr or "")
    with open(os.path.join(work, "import-output.txt"), "w", encoding="utf-8") as f:
        f.write(out)
    if done.returncode != 0:
        print(f"FAIL the import failed ({done.returncode}):\n{out[-4000:]}")
        return 1
    with open(report_path, encoding="utf-8") as f:
        design = json.load(f)["designs"][0]

    failures = []
    references = design.get("references", [])
    linked = [r for r in references if r.get("status") == "linked"]
    if not linked:
        failures.append(f"no document linked: "
                        f"{[(r.get('name'), r.get('status')) for r in references]}")
    if not options.reported:
        # Every document whole, whatever of the top design is imported.
        counted = sorted(sum((r.get("items") or {}).values()) for r in linked)
        if counted != LINKED_ITEMS:
            failures.append(f"the linked documents have {counted} items, expected {LINKED_ITEMS}")
    listed = 0
    partial = []
    for entry in entries(references):
        partial.extend(check_entry(entry, failures))
        listed += len(entry.get("item_notes") or [])
    if listed == 0:
        failures.append("no linked document lists its items")
    print(f"note {listed} items of linked documents listed, {len(partial)} partial")

    # The text report: a line per partial item under its document's line.
    lines = [line.strip() for line in out.splitlines() if line.strip().startswith("partial: ")]
    if len(lines) != len(partial):
        failures.append(f"{len(lines)} partial lines in the text against {len(partial)} partial "
                        f"items listed")
    for item in partial:
        wanted = f"partial: {item.get('name')}: {item.get('note')}"
        if wanted not in lines:
            failures.append(f"the text does not name the partial item: {wanted}")
    if options.reported:
        check_reported(design, references, failures)

    if failures:
        for failure in failures:
            print(f"FAIL {failure}")
        return 1
    print("f3d package item notes: ok")
    return 0


if __name__ == "__main__":
    sys.exit(main())
