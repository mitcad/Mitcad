# SPDX-License-Identifier: MIT
"""Shared parts of the reference move (mitcad#5291): the old reference files,
their headings and anchors, the topic list and the manifest.

The model API reference was one text in three files
(`core/model-api/src/commands.md`, `commands-3.md` and `commands-2.md`, read
in that order). It moves into topic files `core/model-api/src/reference/
<topic>.md`; `manifest.tsv` names each old heading's topic and `move.py`
moves the sections. The scripts run as files (`python3 -I tools/
reference-move/move.py`), never inline.
"""

import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(os.path.dirname(HERE))
SRC_REL = "core/model-api/src"
REF_REL = SRC_REL + "/reference"
SRC = os.path.join(ROOT, SRC_REL)
REF = os.path.join(ROOT, REF_REL)
MANIFEST = os.path.join(HERE, "manifest.tsv")
TOPICS = os.path.join(HERE, "topics.tsv")
OWNERS = os.path.join(HERE, "owners.tsv")

# The old files in the reference's order: the sections moved to
# commands-3.md came before those of commands-2.md (mitcad#4940).
OLD_FILES = ["commands.md", "commands-3.md", "commands-2.md"]

# The title of each old file's stub.
STUB_TITLES = {
    "commands.md": "# MitCad document API",
    "commands-3.md": "# MitCad document API, third part",
    "commands-2.md": "# MitCad document API, second part",
}
STUB_LINE = (
    "The model API reference is in the topic files of "
    "[reference/](reference/README.md). A new section goes at the end of "
    "its topic file, not here."
)

MANIFEST_HEADER = ["source", "occurrence", "level", "topic", "by", "heading"]

HEADING = re.compile(r"^(#{1,6}) (.*)$")


def fail(message):
    print(message, file=sys.stderr)
    sys.exit(1)


def stub_lines(name):
    return [STUB_TITLES[name], "", STUB_LINE]


def stub_text(name):
    return "\n".join(stub_lines(name)) + "\n"


class Heading:
    __slots__ = ("index", "line", "level", "title", "occurrence", "parent")

    def __init__(self, index, line, level, title):
        self.index = index
        self.line = line
        self.level = level
        self.title = title
        # The how-manyth heading of this title in its file (from 1).
        self.occurrence = 1
        # The index of the heading it is in, or None.
        self.parent = None


class Doc:
    """A Markdown text's lines, which of them are code, and its headings,
    found as `core/mcp/src/reference.rs` finds them."""

    def __init__(self, text):
        lines = text.split("\n")
        if lines and lines[-1] == "":
            lines.pop()
        self.lines = lines
        self.code = []
        self.headings = []
        fenced = False
        seen = {}
        for i, line in enumerate(lines):
            if line.lstrip().startswith("```"):
                fenced = not fenced
                self.code.append(True)
                continue
            self.code.append(fenced)
            if fenced:
                continue
            match = HEADING.match(line)
            if match:
                heading = Heading(len(self.headings), i, len(match.group(1)), match.group(2).strip())
                seen[heading.title] = seen.get(heading.title, 0) + 1
                heading.occurrence = seen[heading.title]
                self.headings.append(heading)
        stack = []
        for heading in self.headings:
            while stack and stack[-1].level >= heading.level:
                stack.pop()
            heading.parent = stack[-1].index if stack else None
            stack.append(heading)

    def own_end(self, heading):
        """The line after a heading's own text."""
        nxt = heading.index + 1
        return self.headings[nxt].line if nxt < len(self.headings) else len(self.lines)

    def ancestors(self, heading):
        """The headings a heading is in, outermost first."""
        chain = []
        parent = heading.parent
        while parent is not None:
            chain.append(self.headings[parent])
            parent = self.headings[parent].parent
        return list(reversed(chain))


def slug(title):
    """A heading's anchor as GitHub makes it (and
    `core/mcp/src/api_reference/markdown.rs` `slug`): lower case letters,
    digits, `-` and `_`, spaces as `-`."""
    out = []
    for c in title.replace("`", "").lower():
        if c.isalnum() or c in "-_":
            out.append(c)
        elif c == " ":
            out.append("-")
    return "".join(out)


def anchors(titles):
    """The anchors of a file's headings in order, `-1`, `-2` after the
    first of a kind."""
    counts = {}
    out = []
    for title in titles:
        base = slug(title)
        count = counts.get(base, 0)
        out.append(base if count == 0 else f"{base}-{count}")
        counts[base] = count + 1
    return out


def read_topics():
    """The topics in order: (name, title, holds)."""
    topics = []
    with open(TOPICS, encoding="utf-8") as handle:
        for number, line in enumerate(handle):
            line = line.rstrip("\n")
            if number == 0 or not line.strip():
                continue
            parts = line.split("\t")
            if len(parts) != 3:
                fail(f"topics.tsv line {number + 1}: wants three tab-separated fields")
            topics.append(tuple(parts))
    return topics


class Row:
    __slots__ = ("source", "occurrence", "level", "topic", "by", "heading")

    def __init__(self, source, occurrence, level, topic, by, heading):
        self.source = source
        self.occurrence = int(occurrence)
        self.level = int(level)
        self.topic = topic
        self.by = by
        self.heading = heading

    def key(self):
        return (self.source, self.heading, self.occurrence)

    def fields(self):
        return [self.source, str(self.occurrence), str(self.level), self.topic, self.by, self.heading]


def read_manifest(path=MANIFEST):
    rows = []
    if not os.path.exists(path):
        return rows
    with open(path, encoding="utf-8") as handle:
        for number, line in enumerate(handle):
            line = line.rstrip("\n")
            if number == 0:
                if line.split("\t") != MANIFEST_HEADER:
                    fail("manifest.tsv: its first line must be " + "\t".join(MANIFEST_HEADER))
                continue
            if not line.strip():
                continue
            parts = line.split("\t")
            if len(parts) != len(MANIFEST_HEADER):
                fail(f"manifest.tsv line {number + 1}: wants {len(MANIFEST_HEADER)} tab-separated fields")
            rows.append(Row(*parts))
    return rows


def write_manifest(rows, path=MANIFEST):
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write("\t".join(MANIFEST_HEADER) + "\n")
        for row in rows:
            handle.write("\t".join(row.fields()) + "\n")


def git_show(ref, rel):
    result = subprocess.run(
        ["git", "-C", ROOT, "show", f"{ref}:{rel}"],
        capture_output=True,
        check=False,
    )
    if result.returncode != 0:
        fail(f"git show {ref}:{rel} failed: {result.stderr.decode(errors='replace').strip()}")
    return result.stdout.decode("utf-8")


def read_old(name, ref=None):
    """An old file's text: from the working tree, or from a git ref."""
    if ref:
        return git_show(ref, f"{SRC_REL}/{name}")
    path = os.path.join(SRC, name)
    # The old files are gone since the reference's rewrite (mitcad#5290):
    # a missing one reads as its stub, nothing to move. One a merge brought
    # back holds the sections a branch appended after its stub.
    if not os.path.exists(path):
        return stub_text(name)
    with open(path, encoding="utf-8") as handle:
        return handle.read()


def split_stub(name, text):
    """(whether the text starts with the file's stub, the text after it)."""
    stub = stub_lines(name)
    lines = text.split("\n")
    if lines[: len(stub)] == stub:
        rest = lines[len(stub):]
        return True, "\n".join(rest)
    return False, text


def tracked_files():
    result = subprocess.run(
        ["git", "-C", ROOT, "ls-files", "-z"],
        capture_output=True,
        check=True,
    )
    return [path for path in result.stdout.decode("utf-8").split("\0") if path]
