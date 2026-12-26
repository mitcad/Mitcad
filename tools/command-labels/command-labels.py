#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Every command's toolbar label, as its definition names it (mitcad#5039).

A command button shows, under its icon, the command's short label
(`CommandDef::shortLabel`, else the table of app/framework/RibbonLabels.cpp)
or else its name (its action's text). The app.unit test ribbon_label_fit
measures that label in every catalogue for every command, also those
without a button in the default layout: a user can pin any command, and a
split button shows the variant last used. The test has no window and no
command registry, so this scan lists, from the sources, each command's id
with the context and source of its name and of its own short label, and
the test looks them up as the toolbar does.

What it reads, in app/ less its tests and the test driver (a file name with
`Test`):
- a definition: `<x>.id = <id>;` and after it, before the next `.id =` and
  the end of the function, `<x>.name = <text>;` and `<x>.shortLabel =
  <text>;`;
- a command given with its name: an id as an argument or a field followed
  by its name as the next one (`add("<id>", tr("<name>"), ...)`,
  `{"<id>", tr("<name>")}`, `{"<id>", QT_TRANSLATE_NOOP("View", "<name>")}`).
An id is a literal (`"<id>"`, `QStringLiteral("<id>")`, ...), a constant or
a function returning one (`kCommandId`, `QLatin1String(kFormBridgeCommand)`,
`spaceMouseLockRotationCommand()`: its definition in the same file, else
the one definition of that name in the scan) or a choice of two
(`round ? "<a>" : "<b>"`), the name then a choice of two texts in the same
order. A text is `QObject::tr("...")`, `<Class>::tr("...")` (its context
the class with its namespace, or what its `Q_DECLARE_TR_FUNCTIONS` names),
`tr("...")` (the class of the member function it is in),
`QCoreApplication::translate("<context>", "...")` or
`QT_TRANSLATE_NOOP("<context>", "...")`, with its disambiguation. The
command ids are those of the default layout (its tabs, menus, `unplaced`
and `optional` lists). Of several names of a command, a definition's
`.name =` wins, then a text right after the id as the first argument or
field (a definition's call, or a table of texts set on the actions, which
the toolbar shows), then a text after other arguments; of equal ones the
last read (the files in the order of their paths). A file dialog's filter
(`"Drawing as SVG (*.svg)"`) is no name; an identifier stands for an id
only when it is named as a constant (`kCommandId`) or a command
(`spaceMouseLockRotationCommand`).

The test reads the list and its own table of the commands the scan cannot
read (a name made at run time, a table of several columns); it refuses a
command of the layout that neither has.

  command-labels.py FOLDER LAYOUT --write FILE [--exclude PATH]...
      writes the list: a line per command, sorted by id, its fields
      separated by tabs: the id, the name's context, source and
      disambiguation, the short label's context, source and disambiguation
      (empty without one); `\\t`, `\\n` and `\\\\` escaped. Exits 0.
  command-labels.py FOLDER LAYOUT --check [--catalogue TS] [--exclude PATH]...
      lists each command of the layout the scan finds no name for and, with
      a catalogue (its source file, app/translations/mitcad_<code>.ts), each
      name or short label whose context and source it lacks (a context the
      scan got wrong); exits 1 when there is one.

Run with `python3 -I`; it needs no build.
"""

import argparse
import json
import os
import re
import sys
import xml.etree.ElementTree as ElementTree

SUFFIXES = (".cpp", ".hpp", ".h", ".mm")

LITERAL = r'"(?:[^"\\\n]|\\.)*"'
LITERALS = r"(?:" + LITERAL + r"(?:\s*" + LITERAL + r")*)"
# A translated text: tr() of a class or none, translate() with its context,
# QT_TRANSLATE_NOOP with its context, QT_TR_NOOP.
TEXT = re.compile(
    r"(?:(?P<cls>(?:\w+::)*\w+)\s*::\s*)?(?P<fn>tr|translate|QT_TRANSLATE_NOOP3?|QT_TR_NOOP)\s*\(\s*"
    r"(?:(?P<ctx>" + LITERAL + r")\s*,\s*)?(?P<src>" + LITERALS + r")\s*(?:,\s*(?P<dis>" + LITERAL + r")\s*)?[,)]",
    re.S)
# Where a text may begin, found faster than by TEXT itself, and the class
# before it.
TEXT_CALL = re.compile(r"\b(?:tr|translate|QT_TRANSLATE_NOOP3?|QT_TR_NOOP)\s*\(")
CLASS_BEFORE = re.compile(r"\b(?:\w+::)*\w+\s*::\s*$")
# `x.id = `, `x->id = `.
ID_ASSIGN = re.compile(r"(?:\.|->)\s*id\s*=(?!=)")
NAME_ASSIGN = re.compile(r"(?:\.|->)\s*name\s*=(?!=)")
SHORT_ASSIGN = re.compile(r"(?:\.|->)\s*shortLabel\s*=(?!=)")
# An id as an expression: a literal, a constant or a function's result,
# in a string's constructor or not.
WRAPPER = r"(?:QStringLiteral|QLatin1String|QLatin1StringView|QString::fromLatin1|QString::fromUtf8|QString|qPrintable)"
ID_TERM = re.compile(r"^\s*(?:" + WRAPPER + r"\s*\(\s*)?(?:\"([a-z0-9_]+(?:\.[a-z0-9_]+)+)\"|((?:\w+::)*\w+)\s*"
                     r"(?:\(\s*\))?)\s*\)?\s*$")
# A literal that may be a command id.
ID_LITERAL = re.compile(r"\"([a-z0-9_]+(?:\.[a-z0-9_]+)+)\"")
# What stands before an id literal in a constant's or a function's
# definition (`kCommandId = QStringLiteral(`, `Command() { return `).
CONSTANT = re.compile(r"\b(\w+)\s*(?:\[\s*\])?\s*(?:=|\{)\s*(?:" + WRAPPER + r"\s*\(\s*)?$")
FUNCTION = re.compile(r"\b(\w+)\s*\(\s*\)\s*(?:const\s*)?\{\s*return\s+(?:" + WRAPPER + r"\s*\(\s*)?$")
# Comments, and the literals in which a comment's marks are no comment.
PIECES = re.compile(r"//[^\n]*|/\*.*?(?:\*/|\Z)|\"(?:[^\"\\\n]|\\.)*\"|'(?:[^'\\\n]|\\.)*'", re.S)
# A definition a call makes, up to its first argument.
MADE = re.compile(r"\bCommandDef\s+(\w+)\s*=\s*\w+\s*\(")
# The names of the constants and functions an id is given by (`kCommandId`,
# `spaceMouseLockRotationCommand`), not any variable.
CONSTANT_NAME = re.compile(r"^(?:k[A-Z]\w*|\w*Command)$")
# A member function's definition at the start of a line: its class.
MEMBER = re.compile(r"^[A-Za-z_][\w:<>,*& ]*?\b((?:\w+::)*?\w+)::~?\w+\s*\(", re.M)
# The end of a function at the top level: a closing brace at a line's start.
FUNCTION_END = re.compile(r"^\}", re.M)
DECLARED = re.compile(r"\b(?:struct|class)\s+(\w+)\s*(?::[^{;]*)?\{\s*Q_DECLARE_TR_FUNCTIONS\s*\(\s*([\w:]+)\s*\)")
NAMESPACE = re.compile(r"^namespace\s+(\w+)\s*\{", re.M)
# A conditional's branches: `c ? a : b` (not `::`).
BRANCH = re.compile(r"(?<!:):(?!:)")


def masked(text):
    """The text with its comments blanked (offsets and line breaks kept)."""

    def blank(match):
        piece = match.group(0)
        if piece.startswith(("//", "/*")):
            return re.sub(r"[^\n]", " ", piece)
        return piece

    return PIECES.sub(blank, text)


def texts_in(code):
    """The TEXT matches of the code, in order."""
    for call in TEXT_CALL.finditer(code):
        start = call.start()
        before = CLASS_BEFORE.search(code, max(0, start - 120), start)
        if before:
            start = before.start()
        match = TEXT.match(code, start)
        if match:
            yield match


def unquote(literals):
    """The text of one or more adjacent literals."""
    text = ""
    for piece in re.findall(LITERAL, literals):
        body = piece[1:-1]
        text += re.sub(r"\\(.)", lambda m: {"n": "\n", "t": "\t"}.get(m.group(1), m.group(1)), body)
    return text


def skip_space(code, start):
    """The first offset at or after start that is no space."""
    while start < len(code) and code[start].isspace():
        start += 1
    return start


def forward_end(code, start, comma):
    """The offset of what ends the statement (`;`) or, with comma, the
    argument (`,`) at start, or of the bracket closing the one it is in."""
    depth = 0
    quote = None
    for k in range(start, len(code)):
        c = code[k]
        if quote:
            if c == "\\":
                continue
            if c == quote and code[k - 1] != "\\":
                quote = None
            continue
        if c == '"':
            quote = c
        elif c in "([{":
            depth += 1
        elif c in ")]}":
            if depth == 0:
                return k
            depth -= 1
        elif depth == 0 and (c == ";" or (comma and c == ",")):
            return k
    return len(code)


def backward_start(code, end):
    """The offset just after what opens the argument that ends at end (a
    `(`, `{`, `[`, `,` or `;`)."""
    depth = 0
    k = end - 1
    while k >= 0:
        c = code[k]
        if c in ")]}":
            depth += 1
        elif c in "([{":
            if depth == 0:
                return k + 1
            depth -= 1
        elif depth == 0 and c in ",;":
            return k + 1
        k -= 1
    return 0


def branches(expression):
    """The two branches of `c ? a : b`, or the expression alone."""
    question = expression.find("?")
    if question < 0:
        return [expression]
    parts = BRANCH.split(expression[question + 1:])
    return parts if len(parts) == 2 else []


class Source:
    """A file's code (comments blanked) and what it says about contexts."""

    def __init__(self, path, text):
        self.path = path
        self.code = masked(text)
        self.declared = {m.group(1): m.group(2) for m in DECLARED.finditer(self.code)}
        names = NAMESPACE.findall(self.code)
        self.namespace = "mitcad" if "mitcad" in names else ""
        self.members = [(m.start(), m.group(1)) for m in MEMBER.finditer(self.code)]
        self.constants = {}
        self.literals = set()
        for literal in ID_LITERAL.finditer(self.code):
            self.literals.add(literal.group(1))
            before = self.code[max(0, literal.start() - 120):literal.start()]
            for pattern in (CONSTANT, FUNCTION):
                m = pattern.search(before)
                if m and CONSTANT_NAME.match(m.group(1)):
                    self.constants.setdefault(m.group(1), set()).add(literal.group(1))

    def qualified(self, cls):
        if cls in self.declared:
            return self.declared[cls]
        if cls in ("QObject", "QCoreApplication", "QApplication", "QGuiApplication") or "::" in cls:
            return cls
        return self.namespace + "::" + cls if self.namespace else cls

    def enclosing_class(self, offset):
        cls = ""
        for start, name in self.members:
            if start > offset:
                break
            cls = name
        return cls

    def text_at(self, match):
        """(context, source, disambiguation) of a TEXT match, or None."""
        fn = match.group("fn")
        cls = match.group("cls")
        ctx = match.group("ctx")
        if fn in ("translate", "QT_TRANSLATE_NOOP", "QT_TRANSLATE_NOOP3"):
            if ctx is None:
                return None
            context = unquote(ctx)
        else:
            if ctx is not None:
                return None
            if cls:
                context = self.qualified(cls)
            else:
                enclosing = self.enclosing_class(match.start())
                if not enclosing:
                    return None
                context = self.qualified(enclosing)
        disambiguation = unquote(match.group("dis")) if match.group("dis") else ""
        return (context, unquote(match.group("src")), disambiguation)

    def texts(self, start, end):
        """The texts of the expression from start to end: one, or each
        branch's of a choice of two; [] for another expression."""
        expression = self.code[start:end]
        found = []
        for branch_text in branches(expression):
            offset = start + expression.find(branch_text) if len(branches(expression)) > 1 else start
            stripped = branch_text.strip()
            match = TEXT.match(self.code, offset + branch_text.find(stripped)) if stripped else None
            # The whole branch is the text (not a text made from it).
            if not match or self.code[match.end() - 1] != ")" or match.end() - (offset + branch_text.find(
                    stripped)) != len(stripped):
                return []
            text = self.text_at(match)
            if text is None:
                return []
            found.append(text)
        return found


def files(folders, excludes):
    for folder in folders:
        for root, dirs, names in os.walk(folder):
            dirs.sort()
            if any(os.path.abspath(root).startswith(os.path.abspath(e)) for e in excludes):
                dirs[:] = []
                continue
            for name in sorted(names):
                if name.endswith(SUFFIXES) and "Test" not in name:
                    yield os.path.join(root, name)


def layout_ids(path):
    with open(path, encoding="utf-8") as f:
        layout = json.load(f)
    ids = set()

    def walk(entries):
        for entry in entries:
            if isinstance(entry, str):
                if entry != "-":
                    ids.add(entry)
            elif "command" in entry:
                ids.add(entry["command"])
            elif "entries" in entry:
                walk(entry["entries"])

    for tab in layout.get("tabs", []):
        for group in tab.get("groups", []):
            walk(group.get("entries", []))
    for menu in layout.get("menus", []):
        walk(menu.get("entries", []))
    ids.update(layout.get("unplaced", []))
    ids.update(layout.get("optional", []))
    return ids


def resolve(term, source, constants):
    """The command id an id expression names, or None."""
    match = ID_TERM.match(term)
    if not match:
        return None
    if match.group(1):
        return match.group(1)
    name = match.group(2).split("::")[-1]
    if not CONSTANT_NAME.match(name):
        return None
    values = source.constants.get(name) or constants.get(name)
    return next(iter(values)) if values and len(values) == 1 else None


def ids_of(expression, source, constants):
    """The ids of an id expression: one, or each branch's of a choice of
    two; [] for another expression."""
    found = []
    for branch in branches(expression):
        command = resolve(branch, source, constants)
        if command is None:
            return []
        found.append(command)
    return found


def scan(folders, excludes, ids):
    """{id: ((context, source, disambiguation) of the name, of the short
    label or None)}."""
    sources = []
    edge_labels = {}
    for path in files(folders, excludes):
        if os.path.basename(path) == "RibbonLabels.cpp":
            # The table of short labels, which the test reads itself; its
            # names at the edge of the room (kEdgeNameLabels) are the
            # commands' own short labels.
            with open(path, encoding="utf-8", errors="replace") as f:
                code = f.read()
            block = re.search(r"kEdgeNameLabels\[\]\s*=\s*\{(.*?)\n\};", code, re.S)
            for entry in re.finditer(r'\{"([^"]+)",\s*QT_TRANSLATE_NOOP\("([^"]+)",\s*"((?:[^"\\]|\\.)*)"\)\}',
                                     block.group(1) if block else ""):
                edge_labels[entry.group(1)] = (entry.group(2), unquote('"' + entry.group(3) + '"'), "")
            continue
        with open(path, encoding="utf-8", errors="replace") as f:
            sources.append(Source(path, f.read()))
    # The constants of every file, for one used in another.
    constants = {}
    for source in sources:
        for name, values in source.constants.items():
            constants.setdefault(name, set()).update(values)
    # A file that writes none of the commands' ids, neither as a literal nor
    # by a constant's name, names none of them: it is not looked through.
    naming = {name for name, values in constants.items() if not values.isdisjoint(ids)}
    sources = [source for source in sources
               if not source.literals.isdisjoint(ids) or not naming.isdisjoint(re.findall(r"\w+", source.code))]
    # Each command's names found, with their weight: 3 a definition's
    # `.name =`, 2 a text right after the id as the first argument or field
    # (a definition's call or a table of the actions' texts), 1 a text after
    # other arguments. The heaviest wins; of equal ones the last read.
    names = {}
    shorts = {}

    def found(command, weight, text, into):
        if weight >= into.get(command, (0, None))[0]:
            into[command] = (weight, text)

    for source in sources:
        code = source.code
        # Definitions.
        for match in ID_ASSIGN.finditer(code):
            end = forward_end(code, match.end(), False)
            commands = [c for c in ids_of(code[match.end():end], source, constants)]
            if not commands or not all(c in ids for c in commands):
                continue
            nxt = ID_ASSIGN.search(code, end)
            limit = nxt.start() if nxt else len(code)
            closing = FUNCTION_END.search(code, end)
            if closing and closing.start() < limit:
                limit = closing.start()
            for assign, into in ((NAME_ASSIGN, names), (SHORT_ASSIGN, shorts)):
                assigned = assign.search(code, end, limit)
                if not assigned:
                    continue
                texts = source.texts(assigned.end(), forward_end(code, assigned.end(), False))
                if len(texts) == 1:
                    texts = texts * len(commands)
                if len(texts) == len(commands):
                    for command, text in zip(commands, texts):
                        found(command, 3, text, into)
        # A definition made by a call (`CommandDef sketch = action("<id>",
        # ...)`) whose short label is set after it (`sketch.shortLabel =`).
        for match in MADE.finditer(code):
            argument = forward_end(code, match.end(), True)
            commands = ids_of(code[match.end():argument], source, constants)
            if len(commands) != 1 or commands[0] not in ids:
                continue
            closing = FUNCTION_END.search(code, argument)
            limit = closing.start() if closing else len(code)
            assigned = re.compile(r"\b" + match.group(1) + r"\s*\.\s*shortLabel\s*=(?!=)").search(code, argument, limit)
            if assigned:
                texts = source.texts(assigned.end(), forward_end(code, assigned.end(), False))
                if len(texts) == 1:
                    found(commands[0], 3, texts[0], shorts)
        # Commands given with their names: an id argument, then (after a
        # few arguments that are no text) a text.
        for match in texts_in(code):
            # The text's argument, from the comma before it.
            start = backward_start(code, match.start())
            if start == 0 or code[start - 1] != ",":
                continue
            end = forward_end(code, start, True)
            texts = source.texts(start, end)
            # A file dialog's filter ("... (*.svg)") is no command's name.
            if not texts or any("(*." in text[1] for text in texts):
                continue
            commands = []
            argument = start
            skipped = 0
            for _ in range(4):
                if argument == 0 or code[argument - 1] != ",":
                    break
                previous = backward_start(code, argument - 1)
                commands = ids_of(code[previous:argument - 1], source, constants)
                if commands or source.texts(previous, argument - 1):
                    break
                argument = previous
                skipped += 1
            if not commands or not all(c in ids for c in commands):
                continue
            first = previous > 0 and code[previous - 1] in "({"
            weight = 2 if skipped == 0 and first else 1
            if len(texts) == 1:
                texts = texts * len(commands)
            if len(texts) == len(commands):
                for command, text in zip(commands, texts):
                    found(command, weight, text, names)
    for command, text in edge_labels.items():
        found(command, 3, text, shorts)
    result = {}
    for command in ids:
        if command in names:
            result[command] = (names[command][1], shorts[command][1] if command in shorts else None)
    return result


def escape(text):
    return text.replace("\\", "\\\\").replace("\t", "\\t").replace("\n", "\\n")


def catalogue_texts(path):
    texts = set()
    for context in ElementTree.parse(path).getroot().iter("context"):
        name = context.findtext("name") or ""
        for message in context.iter("message"):
            texts.add((name, message.findtext("source") or "", message.findtext("comment") or ""))
    return texts


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("folder")
    parser.add_argument("layout")
    parser.add_argument("--exclude", action="append", default=[])
    parser.add_argument("--write")
    parser.add_argument("--check", action="store_true")
    parser.add_argument("--catalogue")
    args = parser.parse_args()
    ids = layout_ids(args.layout)
    result = scan([args.folder], args.exclude, ids)
    if args.write:
        lines = []
        for command in sorted(result):
            name, short = result[command]
            fields = [command, *name, *(short or ("", "", ""))]
            lines.append("\t".join(escape(field) for field in fields))
        with open(args.write, "w", encoding="utf-8", newline="\n") as f:
            f.write("\n".join(lines) + "\n")
        return 0
    problems = 0
    for command in sorted(ids - set(result)):
        print(f"{command}: no name found")
        problems += 1
    if args.catalogue:
        texts = catalogue_texts(args.catalogue)
        for command in sorted(result):
            for what, text in zip(("name", "short label"), result[command]):
                if text is not None and text not in texts:
                    print(f"{command}: its {what} {text} is not in the catalogue")
                    problems += 1
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main())
