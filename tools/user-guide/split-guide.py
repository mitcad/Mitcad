#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Splits a user guide written as one file into one file per chapter.

The guide is one file per chapter (mitcad#5699: GitHub shows no Markdown
file as big as the whole guide had grown): docs/user-guide.md is its start,
the introduction and the table of contents, and each `##` chapter is a file
of its own in docs/user-guide/, named after the chapter's heading
(docs/user-guide/sketches.md). This script makes that layout from a guide
that is still one file, the same way every time, so a branch that changed
the one-file guide is carried over by running it again instead of by hand:

  - each `##` heading after the table of contents starts a chapter; its file
    starts with a line that links back to the contents, an empty line, and
    then the chapter's text as it was, headings unchanged;
  - links inside the guide are rewritten: an anchor of the same chapter
    stays `#anchor`, one of another chapter becomes `other.md#anchor`, one
    of the introduction `../user-guide.md#anchor`, and a relative link gets
    `../` in front, as the chapter is one folder down. An anchor that GitHub
    numbered because its heading was repeated in the one file (`-1`, `-2`)
    gets its number within its chapter's file;
  - the start keeps the introduction, with its links to chapter anchors
    rewritten, and gets the table of contents that
    tools/check-guide-contents.py writes;
  - the other Markdown files of the checkout (`git ls-files`) that link to
    `user-guide.md#anchor` of a chapter link to `user-guide/<chapter>.md`
    with the chapter file's anchor.

A guide that is already split (its start has no `##` heading after the
table) is left alone, with exit status 1. A chapter file that the split did
not write (a chapter the guide no longer has) is named, with exit status 1,
and left as it is: delete it and run the script again.

  split-guide.py [--root ROOT]
      splits ROOT/docs/user-guide.md (ROOT: this checkout by default)
  split-guide.py --self-test
      splits a small guide in build/guide-split-self-test/ (the same files,
      overwritten each run) and compares the files with the expected ones

Run with `python3 -I`; it needs no build (the ctest repo.guide-split-self-test).
"""

import argparse
import importlib.util
import os
import re
import subprocess
import sys

sys.dont_write_bytecode = True
HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))

_spec = importlib.util.spec_from_file_location("check_guide_contents",
                                               os.path.join(ROOT, "tools", "check-guide-contents.py"))
gc = importlib.util.module_from_spec(_spec)
_spec.loader.exec_module(gc)

NAV = "This is a chapter of the [MitCad user guide](../user-guide.md#contents)."
LINK = re.compile(r"\]\(([^)\s]+)((?:\s+\"[^\"]*\")?)\)")
OTHER = re.compile(r"(user-guide\.md)#([^)\s\"'>]+)")


class SplitError(Exception):
    pass


def write_if_changed(path, text):
    """Writes text to path unless the file has it already; True if written."""
    if os.path.isfile(path):
        with open(path, encoding="utf-8", newline="") as stream:
            if stream.read() == text:
                return False
    with open(path, "w", encoding="utf-8", newline="\n") as stream:
        stream.write(text)
    return True


def tracked_markdown(root):
    """The Markdown files git tracks under root, relative to it."""
    try:
        listed = subprocess.run(["git", "-C", root, "ls-files", "-z", "--", "*.md"],
                                capture_output=True, check=True).stdout
    except (OSError, subprocess.CalledProcessError):
        return []
    return [name for name in listed.decode("utf-8").split("\0") if name]


def split(root, out=print, others=None):
    """Splits root/docs/user-guide.md; returns the problems found (empty when
    the split is complete). others: the Markdown files (relative to root)
    whose links into the chapters are rewritten; git's list by default."""
    guide = os.path.join(root, "docs", "user-guide.md")
    folder = gc.chapter_folder(guide)
    lines = gc.read(guide)
    span = gc.region(lines)
    if span is None:
        raise SplitError("%s: no table of contents (%s ... %s)" % (guide, gc.BEGIN, gc.END))
    heads = gc.headings(lines)
    chapters = [(i, md) for i, level, md, _ in heads if level == 2 and i > span[1]]
    if not chapters:
        raise SplitError("%s: no ## chapter after the table of contents; the guide is split already" % guide)
    starts = [i for i, _ in chapters] + [len(lines)]

    files = {}
    for ci, md in chapters:
        name = gc.anchor(gc.plain_text(md)) + ".md"
        if name in files.values():
            raise SplitError("%s: two chapters make the file name %s" % (guide, name))
        files[ci] = name

    # Each anchor of the one file -> (its chapter file or None for the
    # introduction, its anchor there). A chapter file is NAV, "", its text.
    new_anchor = {}
    for (ci, md), end in zip(chapters, starts[1:]):
        found = gc.headings([NAV, ""] + lines[ci:end])
        old = [(i, name) for i, _, _, name in heads if ci <= i < end]
        if len(old) != len(found) or any(n - 2 != o - ci for (o, _), (n, _, _, _) in zip(old, found)):
            raise SplitError("%s: the headings of the chapter \"%s\" do not match in its file" % (guide, md))
        for (_, old_name), (_, _, _, name) in zip(old, found):
            new_anchor[old_name] = (files[ci], name)
    for i, _, _, name in heads:
        if i < chapters[0][0]:
            new_anchor[name] = (None, name)

    problems = []

    def chapter_links(text, own):
        def fix(match):
            target, title = match.group(1), match.group(2)
            if target.startswith("#"):
                if target[1:] not in new_anchor:
                    problems.append("%s: a link to the unknown anchor %s" % (own, target))
                    return match.group(0)
                where, name = new_anchor[target[1:]]
                if where is None:
                    return "](../user-guide.md#%s%s)" % (name, title)
                if where == own:
                    return "](#%s%s)" % (name, title)
                return "](%s#%s%s)" % (where, name, title)
            if re.match(r"^[a-z][a-z0-9+.-]*:", target) or target.startswith("/"):
                return match.group(0)
            return "](../%s%s)" % (target, title)
        return LINK.sub(fix, text)

    def start_links(text):
        def fix(match):
            target, title = match.group(1), match.group(2)
            if target.startswith("#"):
                if target[1:] not in new_anchor:
                    problems.append("%s: a link to the unknown anchor %s" % (guide, target))
                    return match.group(0)
                where, name = new_anchor[target[1:]]
                if where is not None:
                    return "](user-guide/%s#%s%s)" % (where, name, title)
            return match.group(0)
        return LINK.sub(fix, text)

    os.makedirs(folder, exist_ok=True)
    for (ci, md), end in zip(chapters, starts[1:]):
        body = "\n".join(lines[ci:end]).rstrip("\n") + "\n"
        text = NAV + "\n\n" + chapter_links(body, files[ci])
        path = os.path.join(folder, files[ci])
        out("%s %s" % ("wrote    " if write_if_changed(path, text) else "unchanged", os.path.relpath(path, root)))

    # The start: the introduction and a table of the chapters in order, which
    # check-guide-contents.py fills with each chapter's ### headings.
    table = [gc.BEGIN, gc.TITLE, ""] + ["- [%s](user-guide/%s)" % (gc.link_text(md), files[ci])
                                        for ci, md in chapters] + [gc.END]
    start = start_links("\n".join(lines[:span[0]] + table).rstrip("\n") + "\n")
    start_lines = gc.updated(guide, start.split("\n"))
    out("%s %s" % ("wrote    " if write_if_changed(guide, "\n".join(start_lines)) else "unchanged",
                   os.path.relpath(guide, root)))

    # Links into the guide's chapters from the checkout's other Markdown files.
    own = {os.path.relpath(guide, root)} | {os.path.relpath(os.path.join(folder, n), root) for n in files.values()}
    for name in (tracked_markdown(root) if others is None else others):
        if name in own or name.startswith(os.path.relpath(folder, root) + "/"):
            continue
        path = os.path.join(root, name)
        if not os.path.isfile(path):
            continue
        with open(path, encoding="utf-8", newline="") as stream:
            text = stream.read()

        def fix_other(match, name=name):
            if match.start() > 0 and re.match(r"[\w.-]", text[match.start() - 1]):
                return match.group(0)
            if match.group(2) not in new_anchor:
                problems.append("%s: a link to the unknown anchor user-guide.md#%s" % (name, match.group(2)))
                return match.group(0)
            where, anchor_name = new_anchor[match.group(2)]
            if where is None:
                return "user-guide.md#" + anchor_name
            return "user-guide/%s#%s" % (where, anchor_name)

        new = OTHER.sub(fix_other, text)
        if new != text and write_if_changed(path, new):
            out("rewrote   %s (links into the chapters)" % name)

    for name in sorted(os.listdir(folder)):
        if name.endswith(".md") and name not in files.values():
            problems.append("%s: a chapter file the guide has no chapter for; delete it and run the script again"
                            % os.path.relpath(os.path.join(folder, name), root))
    return problems


SELF_TEST_GUIDE = """# Guide

Read [the second chapter](#second) or [its options](#options-1), or the
[contents](#contents).

<!-- contents: written by tools/check-guide-contents.py --write after a heading changes; do not edit by hand -->
## Contents

- [First](#first)
<!-- end of contents -->

## First

See [Options](#options) and [the second one](#options-1), the
[contents](#contents) and ![a picture](images/a.png "A picture") and
[the site](https://example.com/x.md#y).

### Options

```
## not a heading
```

## Second

### Options

Back to [first](#first).
"""

SELF_TEST_OTHER = ("See [options](../docs/user-guide.md#options-1), [the contents](docs/user-guide.md#contents)"
                   " and [another guide](my-user-guide.md#options).\n")

SELF_TEST_EXPECTED = {
    "app/notes.md": ("See [options](../docs/user-guide/second.md#options), [the contents](docs/user-guide.md#contents)"
                     " and [another guide](my-user-guide.md#options).\n"),
    "docs/user-guide/first.md": NAV + """

## First

See [Options](#options) and [the second one](second.md#options), the
[contents](../user-guide.md#contents) and ![a picture](../images/a.png "A picture") and
[the site](https://example.com/x.md#y).

### Options

```
## not a heading
```
""",
    "docs/user-guide/second.md": NAV + """

## Second

### Options

Back to [first](first.md#first).
""",
    "docs/user-guide.md": """# Guide

Read [the second chapter](user-guide/second.md#second) or [its options](user-guide/second.md#options), or the
[contents](#contents).

<!-- contents: written by tools/check-guide-contents.py --write after a heading changes; do not edit by hand -->
## Contents

- [First](user-guide/first.md)
  - [Options](user-guide/first.md#options)
- [Second](user-guide/second.md)
  - [Options](user-guide/second.md#options)
<!-- end of contents -->
""",
}


def self_test():
    base = os.path.join(ROOT, "build", "guide-split-self-test")
    os.makedirs(os.path.join(base, "docs", "user-guide"), exist_ok=True)
    os.makedirs(os.path.join(base, "app"), exist_ok=True)
    # Planted files only: no chapter file from an earlier run may stay.
    for name in os.listdir(os.path.join(base, "docs", "user-guide")):
        if name.endswith(".md") and "docs/user-guide/" + name not in SELF_TEST_EXPECTED:
            print("self-test: an unexpected file %s; delete it" % os.path.join(base, "docs", "user-guide", name))
            return False
    write_if_changed(os.path.join(base, "docs", "user-guide.md"), SELF_TEST_GUIDE)
    write_if_changed(os.path.join(base, "app", "notes.md"), SELF_TEST_OTHER)
    ok = True
    try:
        problems = split(base, out=lambda _: None, others=["app/notes.md"])
    except SplitError as error:
        print("self-test: the split failed: %s" % error)
        return False
    if problems:
        print("self-test: problems: %s" % problems)
        ok = False
    for name, expected in SELF_TEST_EXPECTED.items():
        with open(os.path.join(base, name), encoding="utf-8", newline="") as stream:
            got = stream.read()
        if got != expected:
            print("self-test: %s differs from the expected file:\n%s" % (name, got))
            ok = False
    if not gc.check(os.path.join(base, "docs", "user-guide.md"), quiet=True):
        print("self-test: the split guide's table of contents does not pass check-guide-contents.py")
        ok = False
    try:
        split(base, out=lambda _: None, others=[])
        print("self-test: a guide that is split already was split again")
        ok = False
    except SplitError:
        pass
    print("split-guide self-test: %s" % ("ok" if ok else "FAILED"))
    return ok


def main():
    parser = argparse.ArgumentParser(description="Splits the one-file user guide into chapter files.")
    parser.add_argument("--root", default=ROOT, help="the checkout (default: this one)")
    parser.add_argument("--self-test", action="store_true", help="check the script on a small guide")
    args = parser.parse_args()
    if args.self_test:
        return 0 if self_test() else 1
    try:
        problems = split(os.path.abspath(args.root))
    except SplitError as error:
        print(error)
        return 1
    for problem in problems:
        print("PROBLEM", problem)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
