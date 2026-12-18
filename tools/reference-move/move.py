# SPDX-License-Identifier: MIT
"""Moves the old model API reference into its topic files (mitcad#5291).

    python3 -I tools/reference-move/move.py [--rebuild REF] [--no-rewrite]

The reference was one text in three files, `core/model-api/src/
commands.md`, `commands-3.md` and `commands-2.md`, read in that order. It
moves, section by section and verbatim, into the topic files
`core/model-api/src/reference/<topic>.md` that `topics.tsv` lists (in its
order); `manifest.tsv` names each heading's topic. Each old file is left
as a stub: its title and a line that says where the reference is.

- When the old files are whole (the first run, or `--rebuild REF`, which
  reads them from git REF, e.g. a fresh `origin/dev`), every topic file is
  written from scratch.
- When they are stubs, the sections after a stub (a branch made before
  the move appended them, and a merge kept both) are appended to the end
  of their topic files, and the stub is left alone again.
- Since the rewrite (mitcad#5290) the old files are gone, and a missing
  one reads as its stub. One that a merge brought back (a branch made
  before the move appended a section to it) has its sections moved; the
  script then says to remove the file again.

A section keeps its text and its heading. A subsection whose topic is not
its section's gets its section's heading line before it in its topic file
(a context heading), so that it keeps its place (`Feature definitions >
fillet`). Links in moved text are rewritten: to a heading, to its topic
file and its anchor there; to another file, one folder further up.
`anchors.tsv` keeps each old anchor's new place.

Then the links and citations of the rest of the repository are rewritten
(unless `--no-rewrite`): a link to an old file's heading goes to its topic
file's heading; a link to an old file without a heading to
`reference/README.md`; a mention of an old file that names a section
(`commands.md, "Joints"`) to that section's topic file; a mention without
one to the topic of the API names the comment quotes, else to
`reference/README.md`.

Its own check: the sorted lines that are not blank of the moved text equal
those of the topic files, apart from link targets, the topic files'
headers and the context headings.

A heading that `manifest.tsv` does not have stops the move: add the
heading to manifest.tsv (its source file, its occurrence, its level, its
topic, `hand`, the heading), then run this again.
"""

import argparse
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import reflib  # noqa: E402

ANCHORS = os.path.join(reflib.HERE, "anchors.tsv")
# The topics of mentions chosen by hand: a file, a text of the mention's
# line, the topic.
CITATIONS = os.path.join(reflib.HERE, "citations.tsv")
LINK = re.compile(r"\]\(([^()\s]+)\)")
OLD_TARGET = re.compile(r"^(commands(?:-[23])?\.md)(?:#(.*))?$")

# Files whose mentions of the old files are not rewritten: the move's own
# files, toolchain files the maintainers change themselves, and tests whose
# texts must stay as they are.
KEEP = {
    "CLAUDE.md",
    "tools/testrun/src/fingerprint.rs",
    "tools/ui-strings-check/check-ui-strings.cpp",
    "core/mcp/src/lib.rs",
    "core/model-tests/api/src/mcp_reference_tests.rs",
    "core/mcp/examples/api_reference.rs",
    "core/mcp/src/reference_files_tests.rs",
    "docs/development.md",
}
KEEP_PREFIXES = ("tools/reference-move/", reflib.REF_REL + "/")
TEXT_SUFFIXES = (
    ".md", ".rs", ".cpp", ".hpp", ".h", ".c", ".mm", ".py", ".sh", ".ps1", ".cmake", ".txt",
    ".json", ".toml", ".yml", ".yaml", ".qml", ".js", ".ts", ".html", ".css", ".tcl", ".in",
    ".mitcad-ui",
)


class Unit:
    """A heading's own text: its heading line and the lines up to the next
    heading."""

    __slots__ = ("source", "heading", "lines", "topic", "chain")

    def __init__(self, source, heading, lines, topic, chain):
        self.source = source
        self.heading = heading
        self.lines = lines
        self.topic = topic
        # The headings it is in (not the document's title), outermost first.
        self.chain = chain


def heading_line(heading):
    return "#" * heading.level + " " + heading.title


def topic_header(title, holds):
    return [
        f"# {title}",
        "",
        f"The model API reference of {holds}. [README.md](README.md) lists every topic file.",
        "",
    ]


def manifest_index(rows):
    return {row.key(): row for row in rows}


def units_of(source, doc, index, missing):
    units = []
    if doc.headings and any(line.strip() for line in doc.lines[: doc.headings[0].line]):
        reflib.fail(f"{source}: text before its first heading")
    for heading in doc.headings:
        row = index.get((source, heading.title, heading.occurrence))
        if row is None:
            missing.append(f"{source}\t{heading.occurrence}\t{heading.level}\t?\thand\t{heading.title}")
            continue
        if row.topic == "?":
            reflib.fail(f"manifest.tsv: {source} heading {heading.title!r} has no topic yet")
        chain = [h for h in doc.ancestors(heading) if h.level > 1]
        lines = doc.lines[heading.line:doc.own_end(heading)]
        units.append(Unit(source, heading, lines, row.topic, chain))
    return units


def stop_on_missing(missing):
    if missing:
        reflib.fail(
            "headings that manifest.tsv does not have (add the heading to manifest.tsv: "
            "replace ? with its topic, then run `python3 -I tools/reference-move/move.py` "
            "again):\n" + "\n".join(missing)
        )


def emit(units, stack, out, generated, ids):
    """Appends units to a topic file's lines (`out`), each after the context
    headings it needs. `stack` holds the (level, id) of the open headings;
    `ids` gets each unit heading's line in `out`."""
    for unit in units:
        for ancestor in unit.chain:
            key = (unit.source, ancestor.index)
            # Still open (the stack is a chain of rising levels).
            if (ancestor.level, key) in stack:
                continue
            while stack and stack[-1][0] >= ancestor.level:
                stack.pop()
            if out and out[-1].strip():
                out.append("")
            line = heading_line(ancestor)
            out.append(line)
            out.append("")
            generated.append(line)
            stack.append((ancestor.level, key))
        while stack and stack[-1][0] >= unit.heading.level:
            stack.pop()
        if out and out[-1].strip():
            out.append("")
        ids[(unit.source, unit.heading.index)] = len(out)
        out.extend(unit.lines)
        stack.append((unit.heading.level, (unit.source, unit.heading.index)))


def heading_anchors(lines):
    """Each heading's anchor in a file's lines, by its line."""
    doc = reflib.Doc("\n".join(lines))
    names = reflib.anchors([h.title for h in doc.headings])
    return {h.line: name for h, name in zip(doc.headings, names)}


class Places:
    """Where the old anchors are now: (old file, anchor) -> (topic,
    anchor)."""

    def __init__(self):
        self.rows = []
        self.where = {}

    def add(self, source, anchor, topic, new, title):
        self.rows.append((source, anchor, topic, new, title))
        self.where.setdefault((source, anchor), (topic, new))

    def read(self):
        if not os.path.exists(ANCHORS):
            return
        with open(ANCHORS, encoding="utf-8") as handle:
            for number, line in enumerate(handle):
                if number == 0 or not line.strip():
                    continue
                parts = line.rstrip("\n").split("\t")
                self.add(*parts)

    def write(self):
        with open(ANCHORS, "w", encoding="utf-8", newline="\n") as handle:
            handle.write("source\tanchor\ttopic\tnew_anchor\theading\n")
            for row in self.rows:
                handle.write("\t".join(row) + "\n")

    def next_anchor(self, source, title):
        """The anchor a new heading of an old file got there, after the
        headings `anchors.tsv` has."""
        base = reflib.slug(title)
        count = sum(
            1 for row in self.rows if row[0] == source and reflib.slug(row[4]) == base
        )
        return base if count == 0 else f"{base}-{count}"


def rewrite_moved(line, source, topic, places, unresolved):
    """A moved line with its links rewritten for its topic file."""

    def target(match):
        url = match.group(1)
        old = OLD_TARGET.match(url)
        if url.startswith("#") or old:
            file_name = old.group(1) if old else source
            anchor = url[1:] if url.startswith("#") else old.group(2)
            if anchor is None:
                return "](README.md)"
            place = places.where.get((file_name, anchor))
            if place is None:
                # A link to a heading of another old file without its
                # file's name: the one old file that has the heading.
                found = {places.where[(name, anchor)] for name in reflib.OLD_FILES
                         if (name, anchor) in places.where}
                place = next(iter(found)) if len(found) == 1 else None
            if place is None:
                unresolved.append(f"{source}: {url}")
                return match.group(0)
            new_topic, new_anchor = place
            if new_topic == topic:
                return f"](#{new_anchor})"
            return f"]({new_topic}.md#{new_anchor})"
        if re.match(r"^[a-z][a-z0-9+.-]*:", url) or url.startswith("/"):
            return match.group(0)
        return f"](../{url})"

    return LINK.sub(target, line)


def build_topic_files(sources, rows, topics):
    """Every topic file from whole old files: {topic: (lines, generated)}
    and the anchors' places."""
    index = manifest_index(rows)
    missing = []
    docs = {}
    units = []
    for source in reflib.OLD_FILES:
        doc = reflib.Doc(sources[source])
        docs[source] = doc
        units.extend(units_of(source, doc, index, missing))
    stop_on_missing(missing)
    files = {}
    lines_of = {}
    starts = {}
    for topic, title, holds in topics:
        mine = [unit for unit in units if unit.topic == topic]
        out = [] if topic == "core" else topic_header(title, holds)
        generated = list(out)
        starts[topic] = len(out)
        ids = {}
        emit(mine, [], out, generated, ids)
        files[topic] = (out, generated)
        lines_of[topic] = ids
    new_anchor = {}
    for topic, (out, _) in files.items():
        anchors = heading_anchors(out)
        for key, line in lines_of[topic].items():
            new_anchor[key] = anchors[line]
    places = Places()
    for source in reflib.OLD_FILES:
        doc = docs[source]
        old = reflib.anchors([h.title for h in doc.headings])
        for heading, anchor in zip(doc.headings, old):
            row = index[(source, heading.title, heading.occurrence)]
            places.add(source, anchor, row.topic, new_anchor[(source, heading.index)], heading.title)
    unresolved = []
    for topic, (out, _) in files.items():
        code = reflib.Doc("\n".join(out)).code
        heads = set(heading_anchors(out))
        sources = sources_by_line(len(out), lines_of[topic])
        for i in range(starts[topic], len(out)):
            if i < len(code) and not code[i] and i not in heads:
                out[i] = rewrite_moved(out[i], sources[i], topic, places, unresolved)
    return files, places, unresolved, units


def sources_by_line(count, ids):
    """The old file each line of a topic file came from (the unit it is in;
    the lines before the first unit get the first old file)."""
    starts = sorted((line, source) for (source, _), line in ids.items())
    out = []
    current = reflib.OLD_FILES[0]
    k = 0
    for i in range(count):
        while k < len(starts) and starts[k][0] <= i:
            current = starts[k][1]
            k += 1
        out.append(current)
    return out


def normal_line(line):
    line = LINK.sub("]()", line)
    return re.sub(r"\[`?[\w./-]*\.md`?\]", "[]", line)


def check_lines(old_lines, new_lines, generated, what):
    """The move's own check: the same lines that are not blank, apart from
    link targets and generated lines."""
    left = {}
    for line in generated:
        if line.strip():
            left[line] = left.get(line, 0) + 1
    new = []
    for line in new_lines:
        if not line.strip():
            continue
        if left.get(line, 0) > 0:
            left[line] -= 1
            continue
        new.append(normal_line(line))
    old = sorted(normal_line(line) for line in old_lines if line.strip())
    new.sort()
    if old != new:
        only_old = sorted(set(old) - set(new))[:5]
        only_new = sorted(set(new) - set(old))[:5]
        reflib.fail(
            f"the line-set check failed ({what}): {len(old)} old lines, {len(new)} new\n"
            f"only in the old: {only_old}\nonly in the new: {only_new}"
        )
    print(f"line-set check: {len(old)} lines the same ({what})")


def read_ref(topic):
    path = os.path.join(reflib.REF, f"{topic}.md")
    with open(path, encoding="utf-8") as handle:
        return handle.read()


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as handle:
        handle.write(text)


def readme(topics):
    lines = [
        "# MitCad document API reference",
        "",
        "The model API reference, one file per topic. `model_reference` (MCP) and the",
        "generated API reference (`tools/api-reference`) read the files in this order",
        "(`core/mcp/src/lib.rs`, `REFERENCE_FILES`).",
        "",
        "A new section goes at the end of its topic's file, and its headings get rows in",
        "`tools/reference-move/manifest.tsv` (a test checks that every heading has one).",
        "",
        "| Topic file | Holds |",
        "|---|---|",
    ]
    for topic, title, holds in topics:
        lines.append(f"| [{topic}.md]({topic}.md) | {title}: {holds} |")
    return "\n".join(lines) + "\n"


def full_move(sources, rows, topics):
    files, places, unresolved, _ = build_topic_files(sources, rows, topics)
    for topic, (out, _) in files.items():
        write(os.path.join(reflib.REF, f"{topic}.md"), "\n".join(out) + "\n")
    write(os.path.join(reflib.REF, "README.md"), readme(topics))
    for source in reflib.OLD_FILES:
        write(os.path.join(reflib.SRC, source), reflib.stub_text(source))
    places.write()
    old_lines = []
    for source in reflib.OLD_FILES:
        old_lines.extend(reflib.Doc(sources[source]).lines)
    new_lines = []
    generated = []
    for topic, (_, made) in files.items():
        new_lines.extend(reflib.Doc(read_ref(topic)).lines)
        generated.extend(made)
    check_lines(old_lines, new_lines, generated, "all topic files")
    return unresolved


def append_move(pending, rows, topics):
    """Appends the sections after the stubs to their topic files."""
    places = Places()
    places.read()
    index = {}
    for row in rows:
        # A section appended to an old file: its last row of that heading.
        index[(row.source, row.heading)] = row
    missing = []
    by_topic = {}
    old_lines = []
    for source in reflib.OLD_FILES:
        text = pending.get(source, "")
        if not text.strip():
            continue
        doc = reflib.Doc(text)
        old_lines.extend(doc.lines)
        if doc.headings and doc.headings[0].level != 2:
            reflib.fail(f"{source}: a section appended after the stub must start with a ## heading")
        keyed = {}
        for heading in doc.headings:
            row = index.get((source, heading.title))
            if row is None:
                missing.append(f"{source}\t1\t{heading.level}\t?\thand\t{heading.title}")
            else:
                keyed[(source, heading.title, heading.occurrence)] = row
        stop_on_missing(missing)
        for unit in units_of(source, doc, keyed, missing):
            by_topic.setdefault(unit.topic, []).append(unit)
    topic_names = [topic for topic, _, _ in topics]
    unresolved = []
    new_lines = []
    generated = []
    for topic in topic_names:
        units = by_topic.get(topic)
        if not units:
            continue
        before = read_ref(topic).split("\n")
        if before and before[-1] == "":
            before.pop()
        out = list(before)
        ids = {}
        emit(units, [], out, generated, ids)
        anchors = heading_anchors(out)
        for unit in units:
            line = ids[(unit.source, unit.heading.index)]
            old = places.next_anchor(unit.source, unit.heading.title)
            places.add(unit.source, old, topic, anchors[line], unit.heading.title)
        start = len(before)
        code = reflib.Doc("\n".join(out)).code
        sources = sources_by_line(len(out), ids)
        for i in range(start, len(out)):
            if i < len(code) and not code[i] and i not in anchors:
                out[i] = rewrite_moved(out[i], sources[i], topic, places, unresolved)
        write(os.path.join(reflib.REF, f"{topic}.md"), "\n".join(out) + "\n")
        new_lines.extend(read_ref(topic).split("\n")[start:])
    for source in pending:
        write(os.path.join(reflib.SRC, source), reflib.stub_text(source))
        # The old files are gone since the reference's rewrite (mitcad#5290):
        # this one came back with a merge.
        print(f"moved its sections; now remove it: git rm {reflib.SRC_REL}/{source}")
    places.write()
    if old_lines:
        check_lines(old_lines, new_lines, generated, "the appended sections")
    return unresolved


# Rewriting the rest of the repository.

MENTION = re.compile(r"(?<![\w/.-])((?:[\w.-]+/)*)(commands(?:-[23])?\.md)(?![\w-])")
COMMENT_LEAD = re.compile(r"^\s*(?://[/!]?|#+|\*(?!\S)|--|;|<!--|>)?\s?")
# What may come between a mention and the section it names.
AFTER_LEAD = re.compile(
    r"^`?\]?(?:\([^()\s]*\))?(?:'s)?`?\)?\s*(?:[,:;]\s*|\s+)?"
    r"(?:(?:its|the|in|under|see|section|sections|heading)\s+)*\(?"
)
# A section's name in quotes, italics or bold.
QUOTED = r'^(?:\*\*|[“"*])([^"“”*\n]{3,200}?)(?:\*\*|[”"*])'
QUOTED_BEFORE = (
    r'(?:\*\*|[“"*])([^"“”*\n]{3,200}?)(?:\*\*|[”"*])\s*[,)]?\s*'
    r"(?:(?:in|of|from|at|see|the)\s+)*\(?`?\[?`?(?:[\w.-]+/)*$"
)


def headings_by_title(places):
    """Normalised heading -> topics, from anchors.tsv's rows, by old file
    and for all files."""
    def normal(text):
        return " ".join(text.replace("`", "").split()).lower()

    def shown(text):
        return re.sub(r"\s*\((?:[\w-]*#\d+(?:,\s*)?)+\)", "", text)

    by_file = {}
    for source, _, topic, _, title in places.rows:
        for name in {normal(title), normal(shown(title))}:
            by_file.setdefault(source, {}).setdefault(name, set()).add(topic)
            by_file.setdefault("*", {}).setdefault(name, set()).add(topic)
    return by_file, normal


class Rewriter:
    def __init__(self, places, owners):
        self.places = places
        self.titles, self.normal = headings_by_title(places)
        self.owners = owners
        self.counts = {"link": 0, "link-index": 0, "hand": 0, "section": 0, "names": 0, "index": 0}
        self.hand = []
        with open(CITATIONS, encoding="utf-8") as handle:
            for number, line in enumerate(handle):
                parts = line.rstrip("\n").split("\t")
                if number and len(parts) == 3:
                    self.hand.append(tuple(parts))
        self.unresolved = []
        self.by_index = []
        self.by_names = []
        # The longest titles first, for titles not in quotes.
        self.long_titles = sorted(
            (name for name in self.titles["*"] if len(name) >= 5), key=len, reverse=True
        )

    def link(self, path, text):
        folder = os.path.dirname(path)
        root = reflib.ROOT

        def target(match):
            url = match.group(1)
            file_part, _, anchor = url.partition("#")
            if not re.search(r"(^|/)commands(-[23])?\.md$", file_part):
                return match.group(0)
            resolved = os.path.normpath(os.path.join(root, folder, file_part))
            names = {os.path.join(reflib.SRC, name): name for name in reflib.OLD_FILES}
            if resolved not in names:
                return match.group(0)
            ref = os.path.relpath(reflib.REF, os.path.join(root, folder)).replace(os.sep, "/")
            if not anchor:
                # A section named beside the link: its topic file.
                whole = match.string
                topic = self.section_topic(
                    whole[match.end():match.end() + 600], names[resolved]
                ) or self.section_before(whole[max(0, match.start() - 400):match.start()])
                if topic:
                    self.counts["section"] += 1
                    return f"]({ref}/{topic}.md)"
                self.counts["link-index"] += 1
                return f"]({ref}/README.md)"
            place = self.places.where.get((names[resolved], anchor))
            if place is None:
                self.unresolved.append(f"{path}: link {url}")
                return match.group(0)
            self.counts["link"] += 1
            return f"]({ref}/{place[0]}.md#{place[1]})"

        text = LINK.sub(target, text)
        # A link's label that is an old file's name names its topic file.
        label = re.compile(r"\[(`?)((?:[\w.-]+/)*)commands(?:-[23])?\.md\1\]\(([^()\s]*)/([\w-]+\.md)(#[^()\s]*)?\)")

        def relabel(match):
            tick, prefix, ref, name, anchor = match.groups()
            if not ref.endswith("reference"):
                return match.group(0)
            return f"[{tick}{prefix}reference/{name}{tick}]({ref}/{name}{anchor or ''})"

        return label.sub(relabel, text)

    def section_topic(self, after, cited):
        """The topic of the section a mention names in the text after it:
        `commands.md, "Joints"`, `commands.md's *Joints*`,
        `commands.md, Joints`."""
        lines = after.split("\n")[:4]
        joined = " ".join(
            COMMENT_LEAD.sub("", line, count=1) if i else line for i, line in enumerate(lines)
        )[:400]
        lead = AFTER_LEAD.match(joined)
        rest = joined[lead.end():]
        quoted = re.match(QUOTED, rest)
        if quoted:
            for scope in (cited, "*"):
                topic = self.find(scope, self.normal(quoted.group(1)))
                if topic:
                    return topic
            # An API name in quotes: the topic that owns it.
            return self.owners.get(quoted.group(1).strip("` "))
        title = self.normal(rest)
        for name in self.long_titles:
            if title.startswith(name) and (len(title) == len(name) or not title[len(name)].isalnum()):
                topics = self.titles["*"][name]
                if len(topics) == 1:
                    return next(iter(topics))
        return None

    def section_before(self, before):
        """The topic of the section a mention names before it: `"Joints"
        in commands.md`."""
        lines = before.split("\n")[-4:]
        joined = " ".join(COMMENT_LEAD.sub("", line, count=1) if i else line for i, line in enumerate(lines))
        quoted = re.search(QUOTED_BEFORE, joined)
        if quoted:
            return self.find("*", self.normal(quoted.group(1)))
        return None

    def find(self, scope, wanted):
        titles = self.titles.get(scope, {})
        topics = titles.get(wanted)
        if topics is None and len(wanted) >= 4:
            found = set()
            for name, those in titles.items():
                if name.startswith(wanted) or (len(wanted) >= 12 and wanted in name):
                    found |= those
            topics = found or None
        if topics and len(topics) == 1:
            return next(iter(topics))
        return None

    def name_topic(self, text, start, end):
        """The one owning topic of the API names quoted near a mention."""
        window = text[max(0, start - 300):end + 300]
        topics = set()
        for name in re.findall(r"`([a-z][a-z0-9_.]*)`", window):
            owner = self.owners.get(name)
            if owner:
                topics.add(owner)
        for name in re.findall(r'"(?:cmd|query|type)":\s?"([a-z0-9_.]+)"', window):
            owner = self.owners.get(name)
            if owner:
                topics.add(owner)
        return next(iter(topics)) if len(topics) == 1 else None

    def enclosing_topic(self, path, text, start):
        """In a Markdown file, the topic of the section a mention is in: a
        reference heading of the same name as its heading, else the topic
        most of the API names quoted in it have."""
        if not path.endswith(".md"):
            return None
        heads = [m for m in re.finditer(r"(?m)^#{1,6} (.+)$", text)]
        before = [m for m in heads if m.start() < start]
        after = [m for m in heads if m.start() > start]
        if not before:
            return None
        title = re.sub(r"\s*\((?:[\w-]*#\d+(?:,\s*)?)+\)", "", before[-1].group(1))
        topic = self.find("*", self.normal(title))
        if topic:
            return topic
        body = text[before[-1].start():after[0].start() if after else len(text)]
        votes = {}
        for name in re.findall(r"`([a-z][a-z0-9_.]*)`", body):
            owner = self.owners.get(name)
            if owner:
                votes[owner] = votes.get(owner, 0) + 1
        if not votes:
            return None
        ranked = sorted(votes.items(), key=lambda item: -item[1])
        if len(ranked) > 1 and ranked[0][1] == ranked[1][1]:
            return None
        return ranked[0][0]

    def by_hand(self, path, line):
        """The topic `citations.tsv` gives a mention: the row of its file
        whose text its line holds."""
        for row_path, snippet, topic in self.hand:
            if row_path == path and snippet in line:
                return topic
        return None

    def mentions(self, path, text):
        out = []
        last = 0
        for match in MENTION.finditer(text):
            prefix, name = match.group(1), match.group(2)
            line_start = text.rfind("\n", 0, match.start()) + 1
            if text[line_start:match.start()].count("](") > text[line_start:match.start()].count(")"):
                continue
            line_end = text.find("\n", match.end())
            line_text = text[line_start:line_end if line_end >= 0 else len(text)]
            topic = self.by_hand(path, line_text)
            if topic:
                self.counts["hand"] += 1
            else:
                topic = self.section_topic(
                    text[match.end():match.end() + 600], name
                ) or self.section_before(text[max(0, match.start() - 400):match.start()])
                if topic:
                    self.counts["section"] += 1
            if not topic:
                topic = self.name_topic(text, match.start(), match.end()) or self.enclosing_topic(
                    path, text, match.start()
                )
                if topic:
                    self.counts["names"] += 1
                    line = text.count("\n", 0, match.start()) + 1
                    self.by_names.append(f"{path}:{line}: {topic}")
            if topic:
                new = f"{prefix}reference/{topic}.md"
            else:
                self.counts["index"] += 1
                line = text.count("\n", 0, match.start()) + 1
                self.by_index.append(f"{path}:{line}")
                new = f"{prefix}reference/README.md"
            out.append(text[last:match.start()])
            out.append(new)
            last = match.end()
        out.append(text[last:])
        return "".join(out)


def read_owners():
    owners = {}
    if not os.path.exists(reflib.OWNERS):
        return owners
    with open(reflib.OWNERS, encoding="utf-8") as handle:
        for number, line in enumerate(handle):
            if number == 0:
                continue
            parts = line.rstrip("\n").split("\t")
            if len(parts) >= 3 and parts[2] not in ("?", "-"):
                owners[parts[0]] = parts[2]
    # The names an external client may not use (`import_f3d`): by the
    # mapping's name rules.
    import map as mapping  # noqa: E402 (the mapping's rules, beside this file)
    import names as api_names  # noqa: E402

    for name in api_names.all_names():
        if name not in owners:
            topic = mapping.name_topic(name)
            if topic:
                owners[name] = topic
    return owners


def rewrite_repository(places):
    rewriter = Rewriter(places, read_owners())
    changed = 0
    old_paths = {f"{reflib.SRC_REL}/{name}" for name in reflib.OLD_FILES}
    for path in reflib.tracked_files():
        if path in KEEP or path in old_paths or path.startswith(KEEP_PREFIXES):
            continue
        if not path.endswith(TEXT_SUFFIXES) and "." in os.path.basename(path):
            continue
        full = os.path.join(reflib.ROOT, path)
        if not os.path.isfile(full) or os.path.islink(full):
            continue
        try:
            with open(full, encoding="utf-8", newline="") as handle:
                text = handle.read()
        except (UnicodeDecodeError, OSError):
            continue
        if "commands" not in text:
            continue
        new = rewriter.link(path, text)
        new = rewriter.mentions(path, new)
        if new != text:
            with open(full, "w", encoding="utf-8", newline="") as handle:
                handle.write(new)
            changed += 1
    counts = rewriter.counts
    print(
        f"rewritten in {changed} files: {counts['link']} links to headings, "
        f"{counts['link-index']} links to the index, {counts['hand']} mentions by citations.tsv, "
        f"{counts['section']} by their section, {counts['names']} by the names they quote, "
        f"{counts['index']} to the index"
    )
    report = os.path.join(reflib.ROOT, "build", "reference-move")
    os.makedirs(report, exist_ok=True)
    with open(os.path.join(report, "to-index.txt"), "w", encoding="utf-8") as handle:
        handle.write("\n".join(rewriter.by_index) + "\n")
    # The mentions a topic was guessed for by the names near them: worth a
    # look (citations.tsv corrects one).
    with open(os.path.join(report, "by-names.txt"), "w", encoding="utf-8") as handle:
        handle.write("\n".join(rewriter.by_names) + "\n")
    for line in rewriter.unresolved:
        print("unresolved:", line)


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("--rebuild", metavar="REF", help="read the whole old files from git REF")
    parser.add_argument("--no-rewrite", action="store_true", help="leave the rest of the repository")
    args = parser.parse_args()

    topics = reflib.read_topics()
    rows = reflib.read_manifest()
    known = {topic for topic, _, _ in topics}
    for row in rows:
        if row.topic not in known:
            reflib.fail(f"manifest.tsv: {row.heading!r} has topic {row.topic!r}, not one of topics.tsv")
    texts = {source: reflib.read_old(source, args.rebuild) for source in reflib.OLD_FILES}
    stubs = {source: reflib.split_stub(source, text) for source, text in texts.items()}
    if all(not is_stub for is_stub, _ in stubs.values()):
        unresolved = full_move(texts, rows, topics)
    elif args.rebuild:
        reflib.fail(f"{args.rebuild}: its old files are stubs already; run without --rebuild")
    elif all(is_stub for is_stub, _ in stubs.values()):
        pending = {source: rest for source, (_, rest) in stubs.items() if rest.strip()}
        unresolved = append_move(pending, rows, topics) if pending else []
        if not pending:
            print("nothing to move: the old files are stubs")
    else:
        reflib.fail("some old files are stubs and some whole: take the stubs, then run with --rebuild REF")
    for line in unresolved:
        print("unresolved link in the moved text:", line)
    if not args.no_rewrite:
        places = Places()
        places.read()
        rewrite_repository(places)


if __name__ == "__main__":
    main()
