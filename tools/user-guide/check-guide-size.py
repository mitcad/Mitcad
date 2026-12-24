#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Keeps every file of the user guide small enough for GitHub to show.

Help › User Guide and the command panels' Help buttons open the guide on
GitHub, which shows no Markdown file above a size limit (mitcad#5699: the
guide in one file had grown to 2 MB, and GitHub showed "we can't show files
that are this big right now" instead of it). The guide is therefore one
file per chapter (docs/user-guide/<chapter>.md, the start
docs/user-guide.md, its translations docs/user-guide.<code>.md), and this
check fails when any of them is over the cap, 500 KB (500,000 bytes), well
under GitHub's limit. A chapter that grows past it is split into two
chapter files (tools/check-guide-contents.py --write lists the new one).

  check-guide-size.py [--cap BYTES] [FILE...]
      checks the files given, or without any the guide's files of this
      checkout; prints each file over the cap and exits 1 when there is one.
  check-guide-size.py --self-test
      runs the check on planted files (build/guide-size-self-test/, the same
      files overwritten each run): one over the cap must fail, a translated
      guide too, the others pass.

Run with `python3 -I`; it needs no build (the ctest repo.guide-size and
tools/check-all.sh's step guide).
"""

import glob
import os
import sys

ROOT = os.path.dirname(os.path.dirname(os.path.dirname(os.path.abspath(__file__))))
CAP = 500_000


def guide_files(root):
    """The guide's files of a checkout: the start, its translations and the
    chapters."""
    docs = os.path.join(root, "docs")
    files = [os.path.join(docs, "user-guide.md")]
    files += sorted(glob.glob(os.path.join(docs, "user-guide.*.md")))
    files += sorted(glob.glob(os.path.join(docs, "user-guide", "*.md")))
    return [path for path in files if os.path.isfile(path)]


def over_cap(files, cap):
    """(path, size) of each file over the cap."""
    return [(path, os.path.getsize(path)) for path in files if os.path.getsize(path) > cap]


def check(files, cap):
    if not files:
        print("check-guide-size: no guide files")
        return 1
    found = over_cap(files, cap)
    for path, size in found:
        print("%s: %d bytes, over the cap of %d: split the chapter into two files "
              "(tools/check-guide-contents.py --write lists the new one)" % (path, size, cap))
    if found:
        return 1
    largest = max(files, key=os.path.getsize)
    print("check-guide-size: %d guide files under %d bytes, the largest %s at %d"
          % (len(files), cap, os.path.relpath(largest, ROOT), os.path.getsize(largest)))
    return 0


def self_test():
    folder = os.path.join(ROOT, "build", "guide-size-self-test")
    os.makedirs(folder, exist_ok=True)
    small = os.path.join(folder, "small.md")
    exact = os.path.join(folder, "exact.md")
    big = os.path.join(folder, "big.md")
    for path, size in ((small, 10), (exact, 100), (big, 101)):
        with open(path, "w", encoding="utf-8", newline="\n") as handle:
            handle.write("x" * size)
    failures = []
    if over_cap([small, exact], 100):
        failures.append("files at or under the cap are reported")
    if [path for path, _ in over_cap([small, exact, big], 100)] != [big]:
        failures.append("the file over the cap is not the one reported")
    files = guide_files(ROOT)
    if not any(path.endswith(os.path.join("docs", "user-guide.md")) for path in files) or \
            not any(os.sep + "user-guide" + os.sep in path for path in files):
        failures.append("the checkout's guide files (start and chapters) are not found")
    # A translated guide is one of the guide's files, so one that outgrows
    # the cap is reported like a chapter (mitcad#6129).
    docs = os.path.join(folder, "docs")
    os.makedirs(os.path.join(docs, "user-guide"), exist_ok=True)
    translated = os.path.join(docs, "user-guide.xx.md")
    for path, size in ((os.path.join(docs, "user-guide.md"), 10), (translated, 101),
                       (os.path.join(docs, "user-guide", "chapter.md"), 10)):
        with open(path, "w", encoding="utf-8", newline="\n") as handle:
            handle.write("x" * size)
    planted = guide_files(folder)
    if len(planted) != 3 or [path for path, _ in over_cap(planted, 100)] != [translated]:
        failures.append("a translated guide over the cap is not the one reported")
    for failure in failures:
        print("self-test: FAIL: " + failure)
    if not failures:
        print("self-test: ok, a file over the cap fails, one at the cap passes, %d guide files found" % len(files))
    return 1 if failures else 0


def main(argv):
    if argv == ["--self-test"]:
        return self_test()
    cap = CAP
    if len(argv) >= 2 and argv[0] == "--cap":
        cap = int(argv[1])
        argv = argv[2:]
    if any(arg.startswith("-") for arg in argv):
        print(__doc__, file=sys.stderr)
        return 2
    return check(argv or guide_files(ROOT), cap)


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
