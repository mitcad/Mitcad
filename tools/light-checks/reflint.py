# SPDX-License-Identifier: MIT
"""The API reference as `model_reference` reads it (mitcad#5410): a port of
the parts of `core/mcp/src/reference.rs` that decide what a section, a
command's entry and the contents answer, so that the reference lint
(reference-lint.py) checks them without a build. Keep it in step with
reference.rs: each function names the one it follows.

Sizes are in bytes of UTF-8, as Rust's `len()`.
"""

import os
import re

# reference.rs LIMIT, ENTRY_WHOLE (read from the file when it is there).
LIMIT = 64 * 1024
ENTRY_WHOLE = 16 * 1024
ALSO_IN = 20
INTERNAL_MARKER = "<!-- mcp: internal -->"

PARAGRAPH, ITEM, TABLE, CODE = "paragraph", "item", "table", "code"
# A command or query in a code block's line, also where two overlap.
NAMED = re.compile(r'(?="(query|cmd)": ?"([^"]*)")')


def size(text):
    return len(text.encode("utf-8"))


def rust_lines(text):
    """`str::lines`: split at \\n, a \\r before it dropped, no last empty
    line after a final \\n."""
    lines = text.split("\n")
    if lines and lines[-1] == "":
        lines.pop()
    return [line[:-1] if line.endswith("\r") else line for line in lines]


def constants(text):
    """LIMIT and ENTRY_WHOLE as reference.rs defines them (`64 * 1024`)."""
    found = {}
    for name in ("LIMIT", "ENTRY_WHOLE"):
        match = re.search(r"const %s: usize = ([0-9_ *]+);" % name, text)
        if match:
            value = 1
            for factor in match.group(1).replace("_", "").split("*"):
                value *= int(factor.strip())
            found[name] = value
    return found


def normal(text):
    """reference.rs `normal`."""
    return " ".join(text.replace("`", "").split()).lower()


def listed(title):
    """reference.rs `listed`."""
    names = title.rsplit(":", 1)[1] if ":" in title else title
    out = []
    for part in names.split(","):
        for name in part.split(" and "):
            name = normal(name)
            if name:
                out.append(name)
    return out


def shown_title(title):
    """reference.rs `shown_title`: without its issue numbers."""
    def issues(text):
        for part in text.split(","):
            repo, sep, number = part.strip().partition("#")
            if not sep or not number or not number.isdigit() or not number.isascii():
                return False
            if not all((c.isascii() and c.isalnum()) or c in "_-" for c in repo):
                return False
        return True

    shown = ""
    rest = title
    while "(" in rest:
        open_ = rest.find("(")
        close = rest.find(")", open_)
        if close < 0:
            break
        if issues(rest[open_ + 1:close]):
            shown += rest[:open_].rstrip()
        else:
            shown += rest[:close + 1]
        rest = rest[close + 1:]
    shown = (shown + rest).strip()
    return shown if shown else title


def is_name(token):
    """reference.rs `is_name`."""
    return bool(token) and token[0].isascii() and token[0].islower() and all(
        (c.isascii() and (c.islower() or c.isdigit())) or c in "_." for c in token)


def first_cell(line):
    parts = line.split("|")
    return parts[1] if len(parts) > 1 else ""


def api_header(cell):
    words = [w for w in normal(cell).split(" ") if w not in ("/", "or", "and")]
    return bool(words) and all(w in ("command", "commands", "query", "queries") for w in words)


def is_bullet(trimmed):
    if trimmed.startswith("- ") or trimmed.startswith("* "):
        return True
    digits = len(trimmed) - len(trimmed.lstrip("0123456789"))
    return digits > 0 and trimmed[digits:].startswith(". ")


class Heading:
    __slots__ = ("level", "title", "full", "line", "end", "file", "fline")

    def __init__(self, level, title, full, line, file, fline):
        self.level = level
        self.title = title
        self.full = full
        self.line = line
        self.end = 0
        self.file = file
        # Its line in its own file, from 1.
        self.fline = fline


class Block:
    __slots__ = ("start", "end", "kind")

    def __init__(self, start, end, kind):
        self.start = start
        self.end = end
        self.kind = kind


def set_ends(headings, count):
    for i, heading in enumerate(headings):
        heading.end = next((h.line for h in headings[i + 1:] if h.level <= heading.level), count)


def split_blocks(lines, code, headings):
    """reference.rs `split_blocks`."""
    heading_lines = {h.line for h in headings}

    def fence(i):
        return code[i] and lines[i].lstrip().startswith("```")

    def bullet(i):
        trimmed = lines[i].lstrip()
        return len(lines[i]) - len(trimmed) < 2 and is_bullet(trimmed)

    def continues(i):
        return (not code[i] and i not in heading_lines and lines[i].strip()
                and not lines[i].startswith("|") and not bullet(i))

    blocks = []
    count = len(lines)
    i = 0
    while i < count:
        if i in heading_lines or (not code[i] and not lines[i].strip()):
            i += 1
            continue
        start = i
        i += 1
        if code[start]:
            if fence(start):
                while i < count and code[i] and not fence(i):
                    i += 1
                if i < count and fence(i):
                    i += 1
            else:
                while i < count and code[i] and not fence(i):
                    i += 1
            kind = CODE
        elif lines[start].startswith("|"):
            while i < count and not code[i] and lines[i].startswith("|"):
                i += 1
            kind = TABLE
        else:
            while i < count and continues(i):
                i += 1
            kind = ITEM if bullet(start) else PARAGRAPH
        blocks.append(Block(start, i, kind))
    return blocks


class Vocabulary:
    def __init__(self, queries=(), commands=(), features=()):
        self.queries = list(queries)
        self.commands = list(commands)
        self.features = list(features)

    def empty(self):
        return not (self.queries or self.commands or self.features)

    def permits(self, name):
        return name in self.queries or name in self.commands

    def permits_feature(self, name):
        return name in self.features


class Reference:
    """reference.rs `Reference`."""

    def __init__(self, lines, code, headings):
        self.lines = lines
        self.code = code
        self.headings = headings
        self.blocks = split_blocks(lines, code, headings)
        self._starts = [h.line for h in headings]
        self._tables = self._named = None

    @classmethod
    def parse(cls, files):
        """`Reference::parse`: files are (name, text) in the reference's order."""
        lines = []
        file_of = []
        line_in_file = []
        for name, text in files:
            for number, line in enumerate(rust_lines(text), 1):
                lines.append(line)
                file_of.append(name)
                line_in_file.append(number)
        code = []
        headings = []
        fenced = False
        for i, line in enumerate(lines):
            if line.lstrip().startswith("```"):
                fenced = not fenced
                code.append(True)
                continue
            code.append(fenced)
            if fenced:
                continue
            level = len(line) - len(line.lstrip("#"))
            if 1 <= level <= 6 and line[level:].startswith(" "):
                title = line[level:].strip()
                headings.append(Heading(level, title, title, i, file_of[i], line_in_file[i]))
        set_ends(headings, len(lines))
        return cls(lines, code, headings)

    def own_end(self, index):
        return self.headings[index + 1].line if index + 1 < len(self.headings) else len(self.lines)

    def internal(self, start, end):
        for i in range(start, end):
            if self.lines[i].strip():
                return not self.code[i] and self.lines[i].strip() == INTERNAL_MARKER
        return False

    def table_names(self, start, end):
        names = []
        header = None
        for i in range(start, end):
            line = self.lines[i]
            if self.code[i] or not line.startswith("|"):
                header = None
                continue
            if header is None:
                header = (i, api_header(first_cell(line)))
            elif header[1] and i >= header[0] + 2:
                names += [t.strip() for t in first_cell(line).split("`")[1::2] if is_name(t.strip())]
        return names

    def feature_types(self, start, end):
        types = []
        for i in range(start, end):
            if not self.code[i]:
                continue
            rest = self.lines[i]
            while '"type":' in rest:
                rest = rest[rest.find('"type":') + len('"type":'):].lstrip()
                if rest.startswith('"') and '"' in rest[1:]:
                    types.append(rest[1:rest.find('"', 1)])
        return types

    def for_agents(self, vocabulary):
        """`Reference::for_agents`."""
        count = len(self.headings)
        cut = [False] * count
        outer = []
        for i, heading in enumerate(self.headings):
            while outer and self.headings[outer[-1]].level >= heading.level:
                outer.pop()
            start, end = heading.line + 1, self.own_end(i)
            names = self.table_names(start, end)
            permitted = (any(vocabulary.permits(n) for n in names)
                         or any(vocabulary.permits_feature(n) for n in self.feature_types(start, end))
                         or any(vocabulary.permits(n) or vocabulary.permits_feature(n)
                                for n in listed(heading.title)))
            refused = not vocabulary.empty() and bool(names) and not permitted
            with_outer = bool(outer) and cut[outer[-1]] and not permitted
            cut[i] = heading.level > 1 and (self.internal(start, end) or refused or with_outer)
            outer.append(i)
        shown = [not c for c in cut]
        for i in range(count - 1, -1, -1):
            if not shown[i]:
                end = self.headings[i].end
                j = i + 1
                while j < count and self.headings[j].line < end:
                    if shown[j]:
                        shown[i] = True
                        break
                    j += 1
        lines, code, headings = [], [], []
        current = None
        nxt = 0
        for i, line in enumerate(self.lines):
            if nxt < count and self.headings[nxt].line == i:
                heading = self.headings[nxt]
                if shown[nxt]:
                    title = shown_title(heading.title)
                    headings.append(Heading(heading.level, title, heading.full, len(lines), heading.file,
                                            heading.fline))
                    lines.append("#" * heading.level + " " + title)
                    code.append(False)
                current = nxt
                nxt += 1
                continue
            if current is not None and cut[current]:
                continue
            lines.append(line)
            code.append(self.code[i])
        set_ends(headings, len(lines))
        return Reference(lines, code, headings)

    def sections(self):
        return [h for h in self.headings if h.level >= 2]

    def heading_index_of(self, line):
        """The index of the innermost heading at or before a line."""
        lo, hi = 0, len(self._starts)
        while lo < hi:
            mid = (lo + hi) // 2
            if self._starts[mid] <= line:
                lo = mid + 1
            else:
                hi = mid
        return lo - 1 if lo > 0 else None

    def path(self, line):
        return " > ".join(h.title for h in self.sections() if h.line <= line < h.end)

    def text(self, heading):
        return "\n".join(self.lines[heading.line:heading.end])

    def listing(self, name):
        wanted = normal(name)
        return [h for h in self.sections() if wanted in listed(h.title)]

    def find_sections(self, name):
        """`Reference::find_sections`."""
        wanted = normal(name)
        tiers = [
            lambda h: normal(h.title) == wanted or normal(h.full) == wanted,
            lambda h: wanted in listed(h.title),
            lambda h: wanted in normal(h.title) or wanted in normal(h.full),
        ]
        for tier in tiers:
            found = [h for h in self.sections() if tier(h)]
            if found:
                return found
        return []

    def defines(self, line, name):
        text = self.lines[line]
        return f'"type": "{name}"' in text or f'"type":"{name}"' in text

    def feature_section(self, name):
        """`Reference::feature_section`."""
        wanted = normal(name)
        listing = [h for h in self.sections() if wanted in listed(h.title)]
        for heading in listing:
            if self.path(heading.line).startswith("Feature definitions > "):
                return heading
        if listing:
            return listing[0]
        for i in range(len(self.lines)):
            if self.code[i] and self.defines(i, name):
                index = self.heading_index_of(i)
                return self.headings[index] if index is not None else None
        return None

    def tables(self):
        """The rows of every table by the names of their first cell, looked
        through once: ([the header lines], [each header's first cell], {name:
        [(table, row)]}, {a whole first cell: [(table, row)]})."""
        if self._tables is None:
            headers, kinds, by_name, by_cell = [], [], {}, {}
            i = 0
            count = len(self.lines)
            while i < count:
                starts = (self.lines[i].startswith("|") and not self.code[i]
                          and (i == 0 or not self.lines[i - 1].startswith("|")))
                if not starts:
                    i += 1
                    continue
                end = i + 1
                while end < count and self.lines[end].startswith("|"):
                    end += 1
                for row in range(i + 2, end):
                    cell = first_cell(self.lines[row])
                    for name in {t.strip() for t in cell.split("`")[1::2]}:
                        by_name.setdefault(name, []).append((len(headers), row))
                    by_cell.setdefault(normal(cell), []).append((len(headers), row))
                kinds.append(normal(first_cell(self.lines[i])))
                headers.append(i)
                i = end
            self._tables = headers, kinds, by_name, by_cell
        return self._tables

    def row_lines(self, kind, name):
        """`Reference::row_lines`."""
        headers, kinds, by_name, by_cell = self.tables()
        found = {at for at in by_name.get(name, ()) if kind in kinds[at[0]]}
        found.update(by_cell.get(f"{kind} {name}", ()))
        rows = {}
        for table, row in sorted(found):
            rows.setdefault(table, []).append(row)
        return [(headers[table], held) for table, held in rows.items()]

    def rows(self, kind, name):
        out = []
        for header, rows in self.row_lines(kind, name):
            second = self.lines[header + 1] if header + 1 < len(self.lines) else ""
            out.append(f"{self.path(header)}\n\n{self.lines[header]}\n{second}\n"
                       + "\n".join(self.lines[r] for r in rows))
        return out

    def named(self):
        """{(key, name): [the blocks that name it]}: in a code block as
        `"query": "<name>"` or `"cmd": "<name>"` (the space may be left out;
        key "query" or "cmd"), in another block between two backticks (key
        None)."""
        if self._named is None:
            self._named = {}
            for k, block in enumerate(self.blocks):
                found = set()
                for line in self.lines[block.start:block.end]:
                    if block.kind == CODE:
                        if '"query"' in line or '"cmd"' in line:
                            found.update(NAMED.findall(line))
                    elif "`" in line:
                        found.update((None, part) for part in line.split("`")[1:-1])
                for at in found:
                    self._named.setdefault(at, []).append(k)
        return self._named

    def naming(self, kind, name):
        named = self.named()
        return sorted(named.get(("query" if kind == "query" else "cmd", name), []) + named.get((None, name), []))

    def owner(self, block):
        return self.heading_index_of(self.blocks[block].start)

    def home(self, naming):
        weights = []
        for block in naming:
            heading = self.owner(block)
            if heading is None:
                continue
            weight = 3 if self.blocks[block].kind == CODE else 1
            for entry in weights:
                if entry[0] == heading:
                    entry[1] += weight
                    break
            else:
                weights.append([heading, weight])
        if not weights:
            return None
        best = max(w for _, w in weights)
        return next(h for h, w in weights if w == best)

    def introduces(self, block):
        lines = self.lines[self.blocks[block].start:self.blocks[block].end]
        return bool(lines) and lines[-1].rstrip().endswith(":")

    def entry_blocks(self, naming):
        """`Reference::entry_blocks`."""
        count = len(self.blocks)

        def nxt(a, b):
            return b == a + 1 and b < count and self.owner(a) == self.owner(b)

        def kind(block):
            return self.blocks[block].kind

        picked = set()
        for block in naming:
            picked.add(block)
            if kind(block) != PARAGRAPH:
                first = block
                while first > 0 and nxt(first - 1, first) and kind(first - 1) != PARAGRAPH:
                    first -= 1
                if (first > 0 and nxt(first - 1, first) and kind(first - 1) == PARAGRAPH
                        and self.introduces(first - 1)):
                    picked.add(first - 1)
            if kind(block) == PARAGRAPH and self.introduces(block):
                after = block
                while nxt(after, after + 1) and kind(after + 1) != PARAGRAPH:
                    after += 1
                    picked.add(after)
            elif kind(block) == ITEM and self.introduces(block):
                after = block
                while nxt(after, after + 1) and kind(after + 1) == CODE:
                    after += 1
                    picked.add(after)
            elif kind(block) == CODE and nxt(block, block + 1) and kind(block + 1) == PARAGRAPH:
                picked.add(block + 1)
        return sorted(picked)

    def render(self, blocks):
        out = ""
        section = None
        for block in blocks:
            owner = self.owner(block)
            if owner != section:
                if owner is not None:
                    heading = self.headings[owner]
                    if out:
                        out += "\n"
                    path = self.path(heading.line)
                    out += "#" * heading.level + " " + (path or heading.title) + "\n"
                section = owner
            if out:
                out += "\n"
            out += "\n".join(self.lines[self.blocks[block].start:self.blocks[block].end]) + "\n"
        return out

    def item_entry(self, kind, name):
        """`Reference::item_entry`: (section title or None, text) or None."""
        tables = self.row_lines(kind, name)
        naming = self.naming(kind, name)
        if tables:
            header = tables[0][0]
            index = self.heading_index_of(header)
            title = self.headings[index].title if index is not None else None
            return title, "\n\n".join(self.rows(kind, name))
        home = self.home(naming)
        if home is None:
            return None
        heading = self.headings[home]
        own = [b for b in naming if heading.line <= self.blocks[b].start < heading.end]
        whole = self.text(heading) + "\n"
        text = self.render(self.entry_blocks(own)) if size(whole) > ENTRY_WHOLE else whole
        return heading.title, text

    def item_text(self, kind, name):
        """`item`'s entry without `extended`: (section, text), or None when
        the lookup is an error."""
        entry = self.item_entry(kind, name)
        if entry is None and self.listing(name):
            return None, ""
        return entry

    def outline(self):
        """`contents`' outline: the headings of levels 2 and 3."""
        return "".join(("  " if h.level == 3 else "") + h.title + "\n"
                       for h in self.sections() if h.level <= 3)


TOPICS = "tools/reference-move/topics.tsv"
REFERENCE = "core/model-api/src/reference"


def topic_files(root):
    """The topic files in their order (topics.tsv): [(name, text)]."""
    out = []
    with open(os.path.join(root, TOPICS), encoding="utf-8") as handle:
        for number, line in enumerate(handle):
            topic = line.rstrip("\n").split("\t")[0]
            if number == 0 or not topic:
                continue
            path = os.path.join(root, REFERENCE, topic + ".md")
            with open(path, encoding="utf-8") as text:
                out.append((topic + ".md", text.read()))
    return out
