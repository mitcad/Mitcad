#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Every command panel row has its tooltip (mitcad#4943).

A command panel shows one row per input of its definition (`InputDef`,
app/framework/Command.hpp): a label and its field. The input's `tooltip`
is the hover text of both; a row without one says no more than its label
("Radius", "Profile") where the user needs to know what it takes. This scan
reads the command definitions in the sources, without a build, and lists
each panel row that gets no tooltip.

The rows it reads are the calls that make an input with a label:
`selectionInput`, `valueInput`, `choiceInput`, `checkInput`, `textInput`
and `listInput`. A call has its tooltip when the expression it starts
gives one (`.withTooltip(...)`, `.withTooltipFor(...)`), or, when it is put
into a variable (`InputDef x = valueInput(...)`), when the rest of the
block gives that variable one (`x.tooltip = ...`, `x.withTooltip(...)`),
or, when it is appended (`def.inputs.push_back(valueInput(...))`), when
the next statements give the list's last row one
(`def.inputs.back().tooltip = ...`).

These rows need none, as documented in docs/ui-reference/field-actions.md ("Command
panels"):
- a Flip row (`flipInput`): the panel gives its button "Flip the
  direction";
- a disclosure (`.withDisclosure()`, "More"): its label is what it does;
- an fx toggle (`.withFxToggle()`): its label is its tooltip;
- an input picked in a window beside the panel (`.withWindowPick()`): the
  panel draws no row for it;
- an input never shown (`.withVisible([](const CommandState&) { return
  false; })`), which only holds a value for the command;
- a row whose label says it all, marked so in a comment of its own in the
  call or on the line above it: `// No tooltip: <why>`.
An input a helper function returns (`return valueInput(...)`) is not
read: its callers give the tooltip, where the helper's row is used. The
test driver's sources (a file name with `Test`) and the unit tests are not
read: their commands are not the user's.

  check-panel-tooltips.py FOLDER... [--exclude PATH]...
      scans the C++ sources under the folders; prints each row without a
      tooltip as `file:line: <call> <label>: no tooltip` and exits 1 when
      there is one.
  check-panel-tooltips.py --self-test
      runs the scan on planted sources: it must report exactly the planted
      rows without a tooltip.

Run with `python3 -I`; it needs no build (the ctest repo.panel-tooltips).
"""

import argparse
import os
import re
import sys
import tempfile

SUFFIXES = (".cpp", ".hpp", ".h", ".mm", ".cc", ".cxx")

CALLS = ("selectionInput", "valueInput", "choiceInput", "checkInput", "textInput", "listInput")
CALL = re.compile(r"(?<![\w:.])(?:(?:mitcad::)?cmd::)?(" + "|".join(CALLS) + r")\s*\(")
# The definitions of the calls themselves (app/framework/Command.cpp).
DEFINITION = re.compile(r"\bInputDef\s*$")
HAS_TOOLTIP = re.compile(r"\.\s*withTooltip(?:For)?\s*\(")
EXEMPT = re.compile(r"\.\s*with(?:Disclosure|FxToggle|WindowPick)\s*\(\s*\)"
                    r"|\.\s*withVisible\s*\(\s*\[\]\s*\([^)]*\)\s*\{\s*return\s+false\s*;\s*\}\s*\)")
MARKER = re.compile(r"//\s*No tooltip:", re.IGNORECASE)
# What an assignment or an initialisation puts the call into.
ASSIGNED = re.compile(r"(?:\b(?:InputDef|auto)\s*&?\s*)?([A-Za-z_][\w.]*(?:\[[^\]]*\])?)\s*=\s*$")
APPENDED = re.compile(r"([A-Za-z_][\w.]*?)\s*\.\s*(?:push_back|append|emplace_back)\s*\(\s*$")
RETURNED = re.compile(r"\breturn\s*$")

OPEN = "([{"
CLOSE = ")]}"


def blank(text):
    """The source with comments and string contents blanked to spaces and
    underscores, every offset and line kept."""
    out = []
    i = 0
    n = len(text)
    while i < n:
        c = text[i]
        if text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
            out.append(" " * (j - i))
            i = j
        elif text.startswith("/*", i):
            j = text.find("*/", i + 2)
            j = n if j < 0 else j + 2
            out.append(re.sub(r"[^\n]", " ", text[i:j]))
            i = j
        elif c == 'R' and text.startswith('R"', i) and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
            close = text.find("(", i + 2)
            delimiter = text[i + 2:close] if close >= 0 else ""
            j = text.find(")" + delimiter + '"', close)
            j = n if j < 0 else j + len(delimiter) + 2
            out.append(re.sub(r"[^\n]", "_", text[i:j]))
            i = j
        elif c in "\"'":
            j = i + 1
            while j < n and text[j] != c and text[j] != "\n":
                if text[j] == "\\":
                    j += 1
                j += 1
            out.append(c + re.sub(r"[^\n]", "_", text[i + 1:j]) + (c if j < n else ""))
            i = j + 1
        else:
            out.append(c)
            i += 1
    return "".join(out)


def expression_end(code, start):
    """Where the expression that starts at `start` ends: the first `,` or
    `;` outside brackets, or the bracket that closes the one it is in."""
    depth = 0
    i = start
    n = len(code)
    while i < n:
        c = code[i]
        if c in OPEN:
            depth += 1
        elif c in CLOSE:
            if depth == 0:
                return i
            depth -= 1
        elif c in ",;" and depth == 0:
            return i
        elif c == "<" and depth == 0 and code.startswith("<<", i):
            # The next row of a stream (`inputs << a << b`).
            return i
        i += 1
    return n


def block_end(code, start):
    """The end of the brace block `start` is in."""
    depth = 0
    i = start
    n = len(code)
    while i < n:
        c = code[i]
        if c == "{":
            depth += 1
        elif c == "}":
            if depth == 0:
                return i
            depth -= 1
        i += 1
    return n


def marked_text(raw, start, end):
    """Where a row's `// No tooltip:` comment may be: the comment lines right
    above its call (or above the declaration it starts on the line after),
    and its lines from the call to the end of the line it
    ends on (a comment after its comma)."""
    line_start = raw.rfind("\n", 0, start) + 1
    line_end = raw.find("\n", end)
    line_end = len(raw) if line_end < 0 else line_end
    text = raw[line_start:line_end]
    above = raw[:max(0, line_start - 1)].split("\n")
    # A declaration whose call starts on the next line (`const InputDef x =`).
    if above and above[-1].rstrip().endswith("="):
        text = above.pop() + "\n" + text
    while above and above[-1].strip().startswith("//"):
        text = above.pop() + "\n" + text
    return text


def label_of(raw, code, open_paren):
    """The call's second argument as written (its label), on one line."""
    first = expression_end(code, open_paren + 1)
    if first >= len(code) or code[first] != ",":
        return ""
    second = expression_end(code, first + 1)
    return " ".join(raw[first + 1:second].split())


def scan_text(path, raw):
    """The rows of one source without a tooltip: (line, call, label)."""
    code = blank(raw)
    found = []
    for match in CALL.finditer(code):
        start = match.start()
        before = code[max(0, start - 200):start]
        if DEFINITION.search(before):
            continue
        end = expression_end(code, start)
        expression = code[start:end]
        if HAS_TOOLTIP.search(expression) or EXEMPT.search(expression):
            continue
        if MARKER.search(marked_text(raw, start, end)):
            continue
        if RETURNED.search(before):
            continue
        assigned = ASSIGNED.search(before)
        if assigned is not None:
            name = re.escape(assigned.group(1))
            rest = code[end:block_end(code, end)]
            given = re.compile(r"(?<![\w.])" + name + r"\s*\.\s*(?:tooltip(?:For)?\s*=(?!=)|withTooltip(?:For)?\s*\()")
            if given.search(rest):
                continue
        appended = APPENDED.search(before)
        if appended is not None:
            name = re.escape(appended.group(1))
            rest = code[end:block_end(code, end)]
            given = re.compile(
                r"(?<![\w.])" + name + r"\s*\.\s*(?:back|last)\s*\(\s*\)\s*\.\s*"
                r"(?:tooltip(?:For)?\s*=(?!=)|withTooltip(?:For)?\s*\()")
            if given.search(rest[:600]):
                continue
        line = raw.count("\n", 0, start) + 1
        found.append((line, match.group(1), label_of(raw, code, match.end() - 1)))
    return found


def scan(folders, excludes):
    excluded = [os.path.abspath(path) for path in excludes]
    found = []
    for folder in folders:
        for root, dirs, files in os.walk(folder):
            dirs.sort()
            if any(os.path.abspath(root) == path or os.path.abspath(root).startswith(path + os.sep)
                   for path in excluded):
                dirs[:] = []
                continue
            for name in sorted(files):
                if not name.endswith(SUFFIXES) or "Test" in name:
                    continue
                path = os.path.join(root, name)
                if os.path.abspath(path) in excluded:
                    continue
                with open(path, encoding="utf-8", errors="replace") as handle:
                    raw = handle.read()
                for line, call, label in scan_text(path, raw):
                    found.append((path, line, call, label))
    return found


PLANTED = r'''
// SPDX-License-Identifier: MIT
InputDef valueInput(const QString& id, const QString& label, ValueKind kind, const QString& value) {
  return {};
}
InputDef lengthRow(const QString& id, const QString& label) {
  return valueInput(id, label, ValueKind::Length, QStringLiteral("1 mm"));
}
CommandDef planted() {
  CommandDef def;
  def.inputs = {
      selectionInput(QStringLiteral("face"), QObject::tr("Face"), SelectKind::Face, 1, 1)
          .withTooltip(QObject::tr("The face, (with a comma) in the tooltip")),
      choiceInput(QStringLiteral("profile"), QObject::tr("Profile"), kProfiles, QStringLiteral("a")),  // PLANTED
      valueInput(QStringLiteral("radius"), QObject::tr("Radius"), ValueKind::Length, QStringLiteral("6 mm"))
          .withStepMinimum(0.0, true)
          .withVisible([](const CommandState& state) { return f(state, 1, 2); }),  // PLANTED
      valueInput(QStringLiteral("tip"), QObject::tr("Tip"), ValueKind::Length, QString())
          .withTooltipFor([](const CommandState&) { return QString(); }),
      checkInput(QStringLiteral("more"), QObject::tr("More"), false).withDisclosure(),
      checkInput(QStringLiteral("bound"), QObject::tr("Bound"), false).withFxToggle(),
      selectionInput(QStringLiteral("to"), QObject::tr("To"), SelectKind::Face, 0, 1).withWindowPick(),
      textInput(kLoaded, kLoaded).withVisible([](const CommandState&) { return false; }),
      flipInput(QStringLiteral("flip"), QObject::tr("Flip")),
      // No tooltip: the name of the new body, as its label says.
      textInput(QStringLiteral("name"), QObject::tr("Name"), QString()),
  // No tooltip: only what the context menu offers.
  const InputDef picks =
      selectionInput(QStringLiteral("picks"), QObject::tr("Objects"), SelectKind::Body, 1, 0);
      textInput(QStringLiteral("note"), QObject::tr("Note // with slashes"), QString()),  // PLANTED
      lengthRow(QStringLiteral("gap"), QObject::tr("Gap")),
      listInput(QStringLiteral("sets"), QObject::tr("Sets"),
                {valueInput(QStringLiteral("size"), QObject::tr("Size"), ValueKind::Length, QString())  // PLANTED
                     .withVisible(shown)},
                1)
          .withTooltip(QObject::tr("The sets")),
  };
  InputDef depth = valueInput(QStringLiteral("depth"), QObject::tr("Depth"), ValueKind::Length, QString());
  depth.tooltip = QObject::tr("How deep");
  def.inputs.push_back(depth);
  InputDef width = valueInput(QStringLiteral("width"), QObject::tr("Width"), ValueKind::Length, QString());  // PLANTED
  def.inputs.push_back(width);
  def.inputs.push_back(checkInput(QStringLiteral("keep"), QObject::tr("Keep"), true));
  def.inputs.back().tooltip = QObject::tr("Keeps the tools");
  def.inputs.push_back(checkInput(QStringLiteral("join"), QObject::tr("Join"), true));  // PLANTED
  def.inputs << valueInput(QStringLiteral("gap"), QObject::tr("Gap"), ValueKind::Length, QString())  // PLANTED
             << valueInput(QStringLiteral("lip"), QObject::tr("Lip"), ValueKind::Length, QString())
                    .withTooltip(QObject::tr("The lip"));
  const char* text = "valueInput(QStringLiteral(\"no\"), tr(\"In a string\"))";
  /* checkInput(QStringLiteral("old"), QObject::tr("In a comment"), true), */
  return def;
}
'''


def self_test():
    with tempfile.TemporaryDirectory() as folder:
        path = os.path.join(folder, "Planted.cpp")
        with open(path, "w", encoding="utf-8") as handle:
            handle.write(PLANTED)
        # The test driver's sources are not read.
        with open(os.path.join(folder, "TestDriverPlanted.cpp"), "w", encoding="utf-8") as handle:
            handle.write(PLANTED)
        found = scan([folder], [])
    wanted = sorted(index + 1 for index, line in enumerate(PLANTED.split("\n")) if "// PLANTED" in line)
    lines = sorted(line for _, line, _, _ in found)
    # A planted row's line is the line its call starts on; the radius row's
    # mark is on its last line.
    starts = []
    planted = PLANTED.split("\n")
    for line in wanted:
        index = line - 1
        while not CALL.search(planted[index]):
            index -= 1
        starts.append(index + 1)
    starts.sort()
    if lines != starts:
        print(f"self-test: found rows on lines {lines}, planted on {starts}", file=sys.stderr)
        for path, line, call, label in found:
            print(f"  {line}: {call} {label}", file=sys.stderr)
        return 1
    labels = [label for _, _, _, label in found]
    if 'QObject::tr("Note // with slashes")' not in labels:
        print(f"self-test: the labels read are {labels}", file=sys.stderr)
        return 1
    print(f"self-test: ok, {len(found)} planted rows without a tooltip found")
    return 0


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("folders", nargs="*")
    parser.add_argument("--exclude", action="append", default=[])
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    if not args.folders:
        parser.error("name the folders to scan")
    found = scan(args.folders, args.exclude)
    for path, line, call, label in found:
        print(f"{path}:{line}: {call} {label}: no tooltip")
    if found:
        print(f"{len(found)} command panel row(s) without a tooltip: give each one with withTooltip(), "
              "or mark a row whose label says it all with a comment `// No tooltip: <why>` "
              "(tools/panel-help/check-panel-tooltips.py)", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    sys.exit(main())
