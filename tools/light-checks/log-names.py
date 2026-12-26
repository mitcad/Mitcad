#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Log lines that name a design, project or file without the mark a report's log is masked by (mitcad#6885).

A report's log holds no design's, project's or file's name because the name
is marked where it is logged: `logname::design(...)`, `project`, `file`
(app/mcp/LogNames.hpp). In a qDebug, qInfo, qWarning or qCritical statement
this finds, outside such a call,

- a call that gives a name: `documentName()`, `designCueName()`,
  `tabTitleOf(...)`, `QFileInfo(...).fileName()`, a project's `name()`, ...;
- a variable whose last value before the statement, in the same function,
  is such a call (`const QString name = QFileInfo(path).fileName();`);
- a variable without a value there (a parameter, a member) called `design`,
  `projectName`, `m_file`, ...;
- a mark in a statement without `noquote()`: QDebug's quoting writes it out.

  log-names.py [ROOT] [--base REF] [--files F...] [--all]

The files: app/'s .cpp, .hpp and .mm, without its tests and the UI test
driver; the lines the branch added, or with --all every one. Not seen: a
name that came another way (another parameter or member, a list built before);
the masker looks for the remembered names in every line as well. A name
that is no user's (a program's file, a font) goes into SAFE with why.
Run with `python3 -I`.
"""

import bisect
import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "log-names"
LOG = re.compile(r"\bq(?:Debug|Info|Warning|Critical)\s*\(")
MARK = re.compile(r"\blogname::(?:file|design|project|component|text)\s*\(")
# What gives a name, up to its opening parenthesis.
CALL = re.compile(r"\b(?:documentName|documentTitleName|designCueName|communityTabTitle|tabTitleOf|fileNameOf|"
                  r"publishedName|designName|projectName|placeName|completeBaseName|fileName)\s*\("
                  r"|\b(?:m_project|project|state)(?:\.|->)name\s*\(")
ASSIGNED = re.compile(r"\b(?:const\s+)?(?:QString|auto)\s*&?\s+(\w+)\s*=\s*([^;]*);")
# The text left out before a match counts: strings, characters, comments.
TOKEN = re.compile(r'R"\((?:.|\n)*?\)"|"(?:[^"\\\n]|\\.)*"|(?<![\w])\'(?:[^\'\\\n]|\\.)+\'|//[^\n]*|/\*(?:.|\n)*?\*/')
# (the file, a text of the statement): why the name is no user's.
SAFE = {
    ("app/cloud/MainWindowCloudLinks.cpp", "Cloud link: opened version"): "the file's id",
    ("app/cloud/CloudController.cpp", "Cloud: opening"): "the folder's path, which the masker leaves out",
    ("app/files/MainWindowPrint.cpp", "Send to Slicer: "): "the slicer's program; the design's name is marked",
    ("app/framework/SessionLog.cpp", "Previous session"): "MitCad's own log, named by time and process",
    ("app/framework/Language.cpp", "Qt's catalogue"): "a file of the program",
    ("app/print/MaterialsDialog.cpp", "placeName("): "a library's place: the program's, the user's, the design's",
    ("app/print/ProfilesDialog.cpp", "placeName("): "a library's place, as the materials'",
    ("app/report/ReportCenter.cpp", "Crash report"): "MitCad's own file, named by time and process",
    ("app/tutorials/MainWindowTutorials.cpp", "Tutorial: "): "a published tutorial's id, its folder's name",
}


def blanked(text):
    """The text with its strings, characters and comments as spaces, so that every place stays."""
    return TOKEN.sub(lambda found: re.sub(r"[^\n]", " ", found.group()), text)


def closing(text, at):
    """The place after the parenthesis that closes the one at `at`."""
    depth = 0
    for place in range(at, len(text)):
        if text[place] == "(":
            depth += 1
        elif text[place] == ")":
            depth -= 1
            if depth == 0:
                return place + 1
    return len(text)


def statement_end(text, at):
    depth = 0
    for place in range(at, len(text)):
        char = text[place]
        if char in "([{":
            depth += 1
        elif char in ")]}":
            depth -= 1
            if depth < 0:
                return place
        elif char == ";" and depth == 0:
            return place
    return len(text)


def unmarked(statement):
    """The statement with its marked names as spaces."""
    out, at = [], 0
    for found in MARK.finditer(statement):
        if found.start() < at:
            continue
        end = closing(statement, found.end() - 1)
        out.append(statement[at:found.start()] + " " * (end - found.start()))
        at = end
    return "".join(out) + statement[at:]


def function_start(text, at):
    """The place of the last line that is a lone `}` before `at`: a function begins after it."""
    return max(text.rfind("\n}", 0, at), 0)


def findings_of(name, source):
    """(line, what) for each unmarked name in the file's log statements."""
    if not LOG.search(source):
        return []
    text = blanked(source)
    ends = [found.start() for found in re.finditer("\n", text)]
    assigned = list(ASSIGNED.finditer(text))
    starts = [found.start() for found in assigned]
    out = []
    for found in LOG.finditer(text):
        end = statement_end(text, found.start())
        statement = text[found.start():end]
        written = source[found.start():end]
        line = bisect.bisect_left(ends, found.start()) + 1
        last = bisect.bisect_left(ends, end) + 1
        if any(name == file and words in written for file, words in SAFE):
            continue
        if MARK.search(statement) and "noquote" not in statement:
            out.append((line, last, "a marked name without noquote(): the mark is written into the line"))
        rest = unmarked(statement)
        call = CALL.search(rest)
        if call:
            out.append((line, last, f"`{call.group().rstrip('(').strip()}()` gives a name"))
            continue
        used = set(re.findall(r"(?<![\w.>:])([A-Za-z_]\w*)(?!\s*[\w(:]|\s*(?:\.(?!join|section|left|trimmed)|->|\[))", rest))
        values = {}
        begin = bisect.bisect_left(starts, function_start(text, found.start()))
        for given in assigned[begin:bisect.bisect_left(starts, found.start())]:
            if given.end() <= found.start():
                values[given.group(1)] = given.group(2)
        named = sorted(word for word in used
                       if word in values and not MARK.search(values[word]) and names_itself(values[word]))
        # A parameter or a member that says what it is.
        named = named or told_in(rest, values)
        if named:
            out.append((line, last, f"`{named[0]}` is a name"))
    return out


def told_in(statement, values):
    """The names the statement writes as they are (`.arg(design)`, `<< m_file`) that say what they are."""
    out = []
    for found in re.finditer(r"(?<![\w.>:])(?:m_)?(?:design|project|file)(?:Name)?(?=\s*(?:[,);]|<<|$))", statement):
        if found.group() in values:
            continue
        before, depth = statement[:found.start()], 0
        for place in range(len(before) - 1, -1, -1):
            depth += {")": 1, "(": -1}.get(before[place], 0)
            if depth < 0:
                before = before[:place + 1]
                break
        if (depth < 0 and re.search(r"\.arg\s*\($", before)) or (depth == 0 and re.search(r"<<\s*$", before)):
            out.append(found.group())
    return out


def names_itself(value):
    """Whether the value is the name, not something worked out from it: the call ends it, or a case of it."""
    for part in re.split(r"(?<!:)[?:](?!:)", value):
        call = CALL.search(part)
        if (call and re.fullmatch(r"\s*(?:QFileInfo\(.*\)\s*\.|[\w.:>-]*?)\s*", part[:call.start()], re.DOTALL)
                and re.fullmatch(r"\s*(?:\.trimmed\(\)\s*)?", part[closing(part, call.end() - 1):])):
            return True
    return False


def wanted(name):
    return (name.startswith("app/") and name.endswith((".cpp", ".hpp", ".mm")) and not name.startswith("app/tests/")
            and "/TestDriver" not in name)


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    findings = []
    for name in selection.files(wanted, lambda: lclib.walk(selection.root, "app", (".cpp", ".hpp", ".mm"))):
        found = findings_of(name, lclib.read_text(selection.root, name))
        lines = selection.lines(name) if found else None
        for first, last, what in found:
            if lines is None or any(line in lines for line in range(first, last + 1)):
                findings.append(f"{name}:{first}: {what}: mark it for the reports' masker with logname::design, project "
                                "or file (app/mcp/LogNames.hpp)")
    return lclib.report(CHECK, findings, "log lines whose user's name a report would show")


if __name__ == "__main__":
    lclib.run(CHECK, main)
