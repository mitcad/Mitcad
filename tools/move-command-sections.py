#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Moves the oldest sections of app/COMMANDS.md to the end of COMMANDS-3.md.

    python3 tools/move-command-sections.py [--leave BYTES] [repository]

The commands' document is one text in three files, so that no file comes near
the repository's 3 MB limit for one file (mitcad#3105, mitcad#4565,
mitcad#6338). A new section is a file of its own in app/command-notes since
mitcad#6632, so the three files hardly grow and this is needed only if edits
of COMMANDS.md's sections ever fill it.
Whole sections ("## ...") move unchanged from its start, in their order, until
COMMANDS.md has at most --leave bytes (default 2 700 000). The links follow:
those inside the document and those from every other tracked text file. The
introductions of COMMANDS.md and COMMANDS-3.md name the last section moved.

A merge with a newer dev runs it again on dev's files rather than resolving
the moved text by hand. It stops without writing anything when a section would
be lost, doubled or changed other than in its links, or when COMMANDS-3.md
would pass 2 900 000 bytes: then a new file is due.
"""

import argparse
import os
import re
import subprocess
import sys

MAIN, OLD, MIDDLE = "COMMANDS.md", "COMMANDS-3.md", "COMMANDS-2.md"
MOST = 2_900_000
# The introductions' links to the newest section of COMMANDS-3.md.
LAST = re.compile(r"(\[A feature command\]\((?:COMMANDS-3\.md)?#a-feature-command\)\s+to\s+)"
                  r"\[[^\]]*\]\((COMMANDS-3\.md)?#[^)]*\)")
LINK = re.compile(r"(\]\()((?:COMMANDS(?:-[23])?\.md)?)#([^)\s]+)(\))")


def fail(message):
    sys.exit(f"move-command-sections: {message}")


def headings(text):
    """(offset, level, title) of every heading outside the code blocks."""
    found, fence, at = [], None, 0
    for line in text.splitlines(keepends=True):
        mark = re.match(r"\s*(```+|~~~+)", line)
        if mark:
            if fence is None:
                fence = mark[1]
            elif mark[1].startswith(fence):
                fence = None
        elif fence is None and (h := re.match(r"(#{1,6}) +(.*?)\s*$", line)):
            found.append((at, len(h[1]), h[2]))
        at += len(line)
    return found


def anchors(text):
    """The anchor of every heading, as the web view of the repository makes them."""
    seen, out = {}, []
    for _, _, title in headings(text):
        title = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", title)
        slug = re.sub(r"[^\w\- ]", "", title.lower()).replace(" ", "-")
        count = seen.get(slug, 0)
        seen[slug] = count + 1
        out.append(f"{slug}-{count}" if count else slug)
    return out


def split(text):
    """The introduction and the sections."""
    starts = [at for at, level, _ in headings(text) if level == 2] + [len(text)]
    return text[:starts[0]], [text[a:b] for a, b in zip(starts, starts[1:])]


def bare(section):
    """A section without the files its links into the document name."""
    return LINK.sub(r"\1#\3\4", section).rstrip("\n")


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--leave", type=int, default=2_700_000, metavar="BYTES")
    parser.add_argument("repository", nargs="?",
                        default=os.path.join(os.path.dirname(os.path.abspath(__file__)), ".."))
    args = parser.parse_args()
    app = os.path.join(args.repository, "app")

    def read(path):
        with open(path, encoding="utf-8", newline="") as f:
            return f.read()

    texts = {name: read(os.path.join(app, name)) for name in (MAIN, MIDDLE, OLD)}
    before = [bare(s) for name in texts for s in split(texts[name])[1]]
    intro, sections = split(texts[MAIN])
    size, moved = len(texts[MAIN].encode()), 0
    while size > args.leave and moved < len(sections) - 1:
        size -= len(sections[moved].encode())
        moved += 1
    if not moved:
        print(f"nothing to move: {MAIN} has {size} bytes")
        return
    old_intro, old_sections = split(texts[OLD])
    old_sections[-1] = old_sections[-1].rstrip("\n") + "\n\n"
    text = "".join(sections[:moved]).rstrip("\n") + "\n"
    names = set(anchors(text))
    stay = set(anchors("".join([intro] + sections[moved:]))) | set(anchors(texts[OLD]))
    if both := sorted(names & stay):
        fail(f"headings that moved and that stay have the same anchor: {', '.join(both)}")

    def relink(source, was, now):
        """Links of a text that was in the file `was` and is now in `now`."""
        def one(m):
            target = m[2] or was
            if target == MAIN and m[3] in names:
                target = OLD
            return f"{m[1]}{'' if target == now else target}#{m[3]}{m[4]}"
        return LINK.sub(one, source)

    title = headings(sections[moved - 1])[0][2]
    anchor = anchors(sections[moved - 1])[0]

    def introduced(source):
        changed, count = LAST.subn(lambda m: f"{m[1]}[{title}]({m[2] or ''}#{anchor})", source)
        if count != 1:
            fail("an introduction does not name the last section of COMMANDS-3.md as expected")
        return changed

    texts[MAIN] = introduced(relink(intro, MAIN, MAIN)) + relink("".join(sections[moved:]), MAIN, MAIN)
    texts[OLD] = (introduced(relink(old_intro, OLD, OLD)) + relink("".join(old_sections), OLD, OLD)
                  + relink(text, MAIN, OLD))
    texts[MIDDLE] = relink(texts[MIDDLE], MIDDLE, MIDDLE)
    after = [bare(s) for name in texts for s in split(texts[name])[1]]
    if sorted(before) != sorted(after):
        fail("a section would be lost, doubled or changed")
    if len(texts[OLD].encode()) > MOST:
        fail(f"{OLD} would have {len(texts[OLD].encode())} bytes: start a new file")

    outside = re.compile(r"(app/)COMMANDS\.md#([A-Za-z0-9_\-]+)")
    files = subprocess.run(["git", "-C", args.repository, "grep", "-lzI", "app/COMMANDS.md#"],
                           capture_output=True, text=True).stdout.split("\0")
    linked = 0
    for name in filter(None, files):
        path = os.path.join(args.repository, name)
        source = read(path)
        changed = outside.sub(lambda m: f"{m[1]}{OLD if m[2] in names else MAIN}#{m[2]}", source)
        if changed != source and name not in ("app/" + n for n in texts):
            with open(path, "w", encoding="utf-8", newline="") as f:
                f.write(changed)
            linked += 1
    for name, source in texts.items():
        with open(os.path.join(app, name), "w", encoding="utf-8", newline="") as f:
            f.write(source)
    print(f"moved {moved} sections, the last one \"{title}\"; links changed in {linked} other files; "
          + ", ".join(f"{name} {len(source.encode())} bytes" for name, source in texts.items()))


if __name__ == "__main__":
    main()
