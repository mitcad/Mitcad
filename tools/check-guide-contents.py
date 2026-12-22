#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Keeps the user guide's table of contents in step with its headings.

The guide is one file per chapter (mitcad#5699: GitHub shows no Markdown
file as big as the whole guide had grown): docs/user-guide.md is its start,
the introduction and the table of contents, and each `##` chapter is a file
of its own in docs/user-guide/ (docs/user-guide/sketches.md). The table
lists every chapter's `##` heading, a link to its file, and indented under
it the chapter's `###` headings, each a link to the heading's anchor in that
file on GitHub. The chapters are listed in the table's order; a chapter file
the table does not list yet goes at its end, in the order of the file names.
The table sits between two marker comments, `<!-- contents: ... -->` and
`<!-- end of contents -->`; the script writes it, so nobody edits it by
hand. The start has no `##` or `###` heading of its own besides the table's
title (a new chapter is a new file), and each chapter file's first heading
is its `##` heading.

    tools/check-guide-contents.py [--file GUIDE]
        checks the table: exit status 1 when it differs from the headings
        (or is missing), with the expected table printed, or when a file
        breaks the layout above
    tools/check-guide-contents.py --write [--file GUIDE]
        writes the table (in place of the old one, or at the start's end
        when there is none)
    tools/check-guide-contents.py --self-test
        checks the anchors on headings with known GitHub anchors, then
        writes a small guide of three chapters into
        build/guide-contents-self-test/ (the same files, overwritten each
        run) and confirms that the check fails on a renamed heading, on a
        chapter the table leaves out and on a heading in the start, and
        passes again after the table is written

GUIDE is the start (default docs/user-guide.md); its chapters are the
`*.md` files of the folder of the same name without `.md`.
tools/check-all.sh runs the self-test and the check as its step `guide`
(docs/development.md, "The check script").

The anchors are GitHub's: the heading's text as rendered (code spans keep
their text, links their link text, emphasis loses its markers), lowercased;
every character that is not a letter, a mark, a decimal digit, a connector
(`_`), a hyphen or a space is removed; each space becomes a hyphen (so
"A › B" gives "a--b"); a repeated anchor gets "-1", "-2", ... in the order
of the headings, counting every heading level. Headings inside fenced code
blocks are not headings. Setext headings (underlined) are not read: the
guide has none.
"""

import argparse
import html
import os
import re
import sys
import unicodedata

ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
GUIDE = os.path.join(ROOT, "docs", "user-guide.md")
SCRIPT = "tools/check-guide-contents.py"
BEGIN = "<!-- contents: written by %s --write after a heading changes; do not edit by hand -->" % SCRIPT
END = "<!-- end of contents -->"
TITLE = "## Contents"

HEADING = re.compile(r"^ {0,3}(#{1,6})(?:[ \t]+(.*?))?(?:[ \t]+#+)?[ \t]*$")
FENCE = re.compile(r"^\s*(`{3,}|~{3,})")


def plain_text(markdown):
    """A heading's inline Markdown as GitHub renders it to text."""
    spans = []

    def keep(match):
        content = match.group(2)
        if len(content) > 1 and content.startswith(" ") and content.endswith(" ") and content.strip():
            content = content[1:-1]
        spans.append(content)
        return "\0%d\0" % (len(spans) - 1)

    text = re.sub(r"(`+)(.+?)(?<!`)\1(?!`)", keep, markdown)
    text = re.sub(r"!\[([^\]]*)\]\([^)]*\)", r"\1", text)
    text = re.sub(r"\[([^\]]*)\]\([^)]*\)", r"\1", text)
    text = re.sub(r"\[([^\]]*)\]\[[^\]]*\]", r"\1", text)
    text = re.sub(r"<[^>\0]+>", "", text)
    escapes = []

    def escaped(match):
        escapes.append(match.group(1))
        return "\1%d\1" % (len(escapes) - 1)

    text = re.sub(r"\\([!-/:-@\[-`{-~])", escaped, text)
    # Emphasis: every * is a marker; an _ only where it does not join two
    # word characters (snake_case keeps its underscores).
    text = text.replace("*", "")
    text = re.sub(r"(?<![^\W_])_+|_+(?![^\W_])", "", text)
    text = re.sub("\1(\\d+)\1", lambda m: escapes[int(m.group(1))], text)
    text = re.sub("\0(\\d+)\0", lambda m: spans[int(m.group(1))], text)
    return html.unescape(text).strip()


def anchor(text):
    """GitHub's anchor of a heading's rendered text, before duplicates."""
    kept = []
    for ch in text.lower():
        category = unicodedata.category(ch)
        if ch in " -" or category[0] in "LM" or category in ("Nd", "Pc"):
            kept.append(ch)
    return "".join(kept).replace(" ", "-")


def headings(lines):
    """(line index, level, Markdown text, anchor) of every heading."""
    found = []
    seen = {}
    fence = None
    for index, line in enumerate(lines):
        opening = FENCE.match(line)
        if fence is not None:
            if opening and opening.group(1)[0] == fence[0] and len(opening.group(1)) >= len(fence) \
                    and not line.strip()[len(opening.group(1)):].strip():
                fence = None
            continue
        if opening:
            fence = opening.group(1)
            continue
        match = HEADING.match(line)
        if not match:
            continue
        markdown = (match.group(2) or "").strip()
        base = anchor(plain_text(markdown))
        count = seen.get(base, 0)
        seen[base] = count + 1
        name = base if count == 0 else "%s-%d" % (base, count)
        while count > 0 and name in seen:
            count += 1
            name = "%s-%d" % (base, count)
        if name != base:
            seen[name] = 1
        found.append((index, len(match.group(1)), markdown, name))
    return found


def region(lines):
    """(begin, end) line indices of the table's markers, or None."""
    begin = end = None
    for index, line in enumerate(lines):
        if line.strip() == BEGIN and begin is None:
            begin = index
        elif line.strip() == END and begin is not None:
            end = index
            break
    return None if begin is None or end is None else (begin, end)


def link_text(markdown):
    # A link inside a link is not one: such a heading is listed as text.
    if re.search(r"\]\(|\]\[", markdown):
        return plain_text(markdown).replace("[", r"\[").replace("]", r"\]")
    return markdown


def read(path):
    with open(path, encoding="utf-8") as stream:
        return stream.read().split("\n")


def write(path, lines):
    with open(path, "w", encoding="utf-8", newline="\n") as stream:
        stream.write("\n".join(lines))


def chapter_folder(guide):
    """The folder of the guide's chapter files: the start's path without .md."""
    return os.path.splitext(guide)[0]


# A chapter's row of the table: "- [Heading](user-guide/file.md)".
LISTED = re.compile(r"^- \[.*\]\(([^)#\s]+)(?:#[^)\s]*)?\)\s*$")


def chapters(guide, lines):
    """The chapter files' names in the table's order: those the table lists,
    then the others in the order of their names."""
    folder = chapter_folder(guide)
    present = sorted(n for n in os.listdir(folder) if n.endswith(".md")) if os.path.isdir(folder) else []
    prefix = os.path.basename(folder) + "/"
    order = []
    span = region(lines)
    if span is not None:
        for line in lines[span[0]:span[1]]:
            match = LISTED.match(line)
            if match and match.group(1).startswith(prefix):
                name = match.group(1)[len(prefix):]
                if name in present and name not in order:
                    order.append(name)
    return order + [name for name in present if name not in order]


def layout_problems(guide, lines):
    """What breaks the guide's layout: a heading of the start outside the
    table, a chapter that does not start with its ## heading, no chapter."""
    problems = []
    span = region(lines)
    for index, level, markdown, _ in headings(lines):
        if level >= 2 and not (span is not None and span[0] <= index <= span[1]):
            problems.append("%s:%d: the start has the heading \"%s\"; a chapter goes in a file of its own in %s/"
                            % (guide, index + 1, markdown, chapter_folder(guide)))
    names = chapters(guide, lines)
    if not names:
        problems.append("%s: no chapter files in %s/" % (guide, chapter_folder(guide)))
    for name in names:
        path = os.path.join(chapter_folder(guide), name)
        found = headings(read(path))
        if not found or found[0][1] != 2:
            problems.append("%s: the first heading is not the chapter's ## heading" % path)
    return problems


def expected_table(guide, lines):
    """The table's lines (markers included) for the chapters' headings."""
    prefix = os.path.basename(chapter_folder(guide))
    entries = []
    for name in chapters(guide, lines):
        link = "%s/%s" % (prefix, name)
        found = headings(read(os.path.join(chapter_folder(guide), name)))
        for position, (_, level, markdown, anchor_name) in enumerate(found):
            if level == 2:
                # The chapter's own heading opens its file at the top.
                target = link if position == 0 else "%s#%s" % (link, anchor_name)
                entries.append("- [%s](%s)" % (link_text(markdown), target))
            elif level == 3:
                entries.append("  - [%s](%s#%s)" % (link_text(markdown), link, anchor_name))
    return [BEGIN, TITLE, ""] + entries + [END]


def updated(guide, lines):
    """The start's lines with the table written into them."""
    span = region(lines)
    if span is not None:
        return lines[:span[0]] + expected_table(guide, lines) + lines[span[1] + 1:]
    end = len(lines)
    while end > 0 and not lines[end - 1].strip():
        end -= 1
    return lines[:end] + [""] + expected_table(guide, lines) + [""]


def check(path, quiet=False):
    lines = read(path)
    problems = layout_problems(path, lines)
    span = region(lines)
    expected = expected_table(path, lines)
    if not problems and span is not None and lines[span[0]:span[1] + 1] == expected:
        if not quiet:
            count = sum(1 for line in expected if line.lstrip().startswith("- ["))
            print("%s: the table of contents matches the %d headings of its %d chapters"
                  % (path, count, len(chapters(path, lines))))
        return True
    if not quiet:
        for problem in problems:
            print(problem)
        if span is None or lines[span[0]:span[1] + 1] != expected:
            why = "differs from the headings" if span is not None else "is missing (no %s marker)" % END
            print("%s: the table of contents %s. Run %s --write, or put in this table:" % (path, why, SCRIPT))
            print()
            print("\n".join(expected))
    return False


SAMPLES = [
    # (heading's Markdown, GitHub's anchor) in one document, in order.
    ("A project's viewer", "a-projects-viewer"),
    ("Help › User Guide", "help--user-guide"),
    ("Save As…", "save-as"),
    ("Connect AI Assistant...", "connect-ai-assistant"),
    ("`mitcad-cli` commands", "mitcad-cli-commands"),
    ("The `solid.extrude` command", "the-solidextrude-command"),
    ("Gear Pair — Belt Drive", "gear-pair--belt-drive"),
    ("Pages 1–3 – an en dash", "pages-13--an-en-dash"),
    ("snake_case and 2D/3D", "snake_case-and-2d3d"),
    ("*Emphasis* and **strong** and _under_", "emphasis-and-strong-and-under"),
    ("A [link](https://example.org) in it", "a-link-in-it"),
    (".f3d import", "f3d-import"),
    ("1. When you need configurations", "1-when-you-need-configurations"),
    ("Options", "options"),
    ("Options", "options-1"),
    ("Options", "options-2"),
    ("Größe & Maß", "größe--maß"),
    ("Closing hashes ##", "closing-hashes"),
]


def self_test():
    failures = []
    document = ["# Title", ""]
    for markdown, _ in SAMPLES:
        document += ["### " + markdown, "", "```", "## Not a heading in a fence", "```", ""]
    found = headings(document)[1:]
    if len(found) != len(SAMPLES):
        failures.append("%d headings read, %d expected" % (len(found), len(SAMPLES)))
    for (markdown, wanted), (_, _, _, name) in zip(SAMPLES, found):
        if name != wanted:
            failures.append("'%s': anchor '%s', GitHub's is '%s'" % (markdown, name, wanted))

    # A small guide of three chapters (the same files each run, overwritten):
    # written, checked; a heading renamed, a chapter left out of the table
    # and a heading in the start each fail the check, and the written table
    # passes again with the change in it, in the table's order.
    folder = os.path.join(ROOT, "build", "guide-contents-self-test")
    os.makedirs(os.path.join(folder, "guide"), exist_ok=True)
    start = os.path.join(folder, "guide.md")
    intro = ["# A guide", "", "Its introduction."]
    write(start, intro + [""])
    for name, title in (("alpha.md", "Alpha"), ("beta.md", "Beta"), ("gamma.md", "Gamma")):
        write(os.path.join(folder, "guide", name),
              ["A chapter of [the guide](../guide.md).", "", "## " + title, "", "### Options", "",
               "```", "### Not a heading in a fence", "```", "", "### Options", ""])
    write(start, updated(start, read(start)))
    if not check(start, quiet=True):
        failures.append("the table, just written, does not pass")
    expected_rows = ["- [Alpha](guide/alpha.md)", "  - [Options](guide/alpha.md#options)",
                     "  - [Options](guide/alpha.md#options-1)", "- [Beta](guide/beta.md)"]
    rows = read(start)
    if any(row not in rows for row in expected_rows):
        failures.append("the written table lacks one of %s" % expected_rows)
    # The table's order is kept: Gamma moved first stays first.
    lines = read(start)
    gamma = lines.index("- [Gamma](guide/gamma.md)")
    moved = lines[gamma:gamma + 3]
    del lines[gamma:gamma + 3]
    first = lines.index("- [Alpha](guide/alpha.md)")
    lines[first:first] = moved
    write(start, lines)
    if not check(start, quiet=True):
        failures.append("the check fails after a chapter was moved in the table")
    # A renamed heading.
    beta = os.path.join(folder, "guide", "beta.md")
    renamed = "Options renamed in the self-test"
    lines = read(beta)
    lines[lines.index("### Options")] = "### " + renamed
    write(beta, lines)
    if check(start, quiet=True):
        failures.append("the check passes after a heading was renamed")
    write(start, updated(start, read(start)))
    if not check(start, quiet=True):
        failures.append("the check fails after the table was written again")
    link = "  - [%s](guide/beta.md#%s)" % (renamed, anchor(plain_text(renamed)))
    if link not in read(start):
        failures.append("the new table has no entry %s" % link.strip())
    # A chapter the table does not list goes at its end.
    lines = read(start)
    alpha = lines.index("- [Alpha](guide/alpha.md)")
    del lines[alpha:alpha + 3]
    write(start, lines)
    if check(start, quiet=True):
        failures.append("the check passes with a chapter left out of the table")
    write(start, updated(start, read(start)))
    lines = read(start)
    if not check(start, quiet=True) or lines[lines.index(END) - 3] != "- [Alpha](guide/alpha.md)":
        failures.append("the chapter left out is not at the written table's end")
    if lines.index("- [Gamma](guide/gamma.md)") > lines.index("- [Beta](guide/beta.md)"):
        failures.append("the written table lost the table's order")
    # A chapter heading in the start.
    write(start, read(start) + ["## A chapter in the start", ""])
    if check(start, quiet=True):
        failures.append("the check passes with a ## heading in the start")
    for failure in failures:
        print("self-test: FAIL: " + failure)
    if not failures:
        print("self-test: %d anchors as GitHub's; a renamed heading, a chapter left out and a heading in "
              "the start fail the check, the written table passes in the table's order" % len(SAMPLES))
    return not failures


def main():
    parser = argparse.ArgumentParser(description="The user guide's table of contents.")
    parser.add_argument("--file", default=GUIDE,
                        help="the guide's start (default docs/user-guide.md; chapters in docs/user-guide/)")
    parser.add_argument("--write", action="store_true", help="write the table into the guide")
    parser.add_argument("--self-test", action="store_true", help="check the check itself")
    args = parser.parse_args()
    if args.self_test:
        return 0 if self_test() else 1
    if args.write:
        lines = read(args.file)
        new = updated(args.file, lines)
        if new != lines:
            write(args.file, new)
            print("%s: the table of contents written" % args.file)
        else:
            print("%s: the table of contents was up to date" % args.file)
        return 0
    return 0 if check(args.file) else 1


if __name__ == "__main__":
    sys.exit(main())
