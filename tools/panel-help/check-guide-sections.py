#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The command panels' Help finds its User Guide section (mitcad#4943).

A command panel's Help button opens the User Guide at the command's
section: the heading app/commands/GuideSections.cpp names for the command's
id, in the chapter file of docs/user-guide/ that has the heading (the build
finds it, app/commands/guide-chapters.cmake, mitcad#5699), at its anchor as
GitHub makes it (guideAnchor, app/framework/UserGuide.hpp). This scan reads
that table and the guide's chapters and fails on a row whose heading no
chapter has, or the chapters have more than once (GitHub numbers the second
anchor in a file, which the app does not, and the build would take the
first file's), on a command id listed twice, and on an id no source under
the app folder names (a command renamed or removed).

  check-guide-sections.py TABLE APP GUIDE...
      TABLE app/commands/GuideSections.cpp, APP the app/ folder, GUIDE each
      chapter file docs/user-guide/*.md; prints each bad row as
      `file:line: ...` and exits 1 when there is one.
  check-guide-sections.py --self-test
      runs the scan on a planted table and guide: it must report exactly
      the planted bad rows.

Run with `python3 -I`; it needs no build (the ctest repo.guide-sections).
"""

import os
import re
import sys
import tempfile

ROW = re.compile(r'^\s*\{\s*"([a-z0-9_.]+)"\s*,\s*"((?:[^"\\]|\\.)*)"\s*\}\s*,', re.MULTILINE)
HEADING = re.compile(r"^#{1,6}\s+(.*?)\s*#*\s*$")
SUFFIXES = (".cpp", ".hpp", ".mm")


def headings(guides):
    """The headings of the guide's files with their counts over all of
    them, outside fenced code."""
    counts = {}
    for guide in guides:
        fenced = False
        with open(guide, encoding="utf-8") as handle:
            for line in handle:
                if line.lstrip().startswith("```"):
                    fenced = not fenced
                    continue
                if fenced:
                    continue
                match = HEADING.match(line)
                if match:
                    counts[match.group(1)] = counts.get(match.group(1), 0) + 1
    return counts


def named_ids(app, table):
    """Every quoted dotted id in the app's sources, but the table's own."""
    ids = set()
    pattern = re.compile(r'"([a-z0-9_]+\.[a-z0-9_.]+)"')
    for root, dirs, files in os.walk(app):
        dirs.sort()
        for name in files:
            path = os.path.join(root, name)
            if not name.endswith(SUFFIXES) or os.path.abspath(path) == os.path.abspath(table):
                continue
            with open(path, encoding="utf-8", errors="replace") as handle:
                ids.update(pattern.findall(handle.read()))
    return ids


def check(table, app, guides):
    with open(table, encoding="utf-8") as handle:
        text = handle.read()
    counts = headings(guides)
    ids = named_ids(app, table)
    problems = []
    seen = {}
    rows = 0
    for match in ROW.finditer(text):
        rows += 1
        line = text.count("\n", 0, match.start()) + 1
        command, heading = match.group(1), match.group(2).replace('\\"', '"')
        where = f"{table}:{line}"
        if command in seen:
            problems.append(f"{where}: {command} is listed twice (first on line {seen[command]})")
        seen.setdefault(command, line)
        if counts.get(heading, 0) == 0:
            problems.append(f"{where}: {command}: the guide's chapters have no heading \"{heading}\"")
        elif counts[heading] > 1:
            problems.append(f"{where}: {command}: the guide's chapters have the heading \"{heading}\" "
                            f"{counts[heading]} times; name a heading they have once")
        if command not in ids:
            problems.append(f"{where}: no source of the app names the command {command}")
    if rows == 0:
        problems.append(f"{table}: no rows read")
    return problems


def self_test():
    with tempfile.TemporaryDirectory() as folder:
        app = os.path.join(folder, "app")
        os.makedirs(app)
        table = os.path.join(app, "GuideSections.cpp")
        with open(table, "w", encoding="utf-8") as handle:
            handle.write('const GuideSection kGuideSections[] = {\n'
                         '    {"solid.router_edge", "Router Edge"},\n'
                         '    {"solid.chamfer", "Chamfer"},\n'
                         '    {"solid.fillet", "Rules"},\n'            # planted: twice in the guide
                         '    {"solid.shell", "Shell"},\n'            # planted: no such heading
                         '    {"solid.chamfer", "Chamfer"},\n'        # planted: listed twice
                         '    {"solid.gone", "Router Edge"},\n'       # planted: no source names it
                         '};\n')
        with open(os.path.join(app, "Commands.cpp"), "w", encoding="utf-8") as handle:
            handle.write('def.id = QStringLiteral("solid.router_edge");\n'
                         'action("solid.chamfer", tr("Chamfer"));\n'
                         'action("solid.fillet", tr("Fillet"));\n'
                         'action("solid.shell", tr("Shell"));\n')
        # Two chapters: "Rules" once in each is twice in the guide.
        modify = os.path.join(folder, "modify-features.md")
        with open(modify, "w", encoding="utf-8") as handle:
            handle.write("## Modify features\n\n### Router Edge\n\ntext\n\n#### Rules\n\n"
                         "```\n### Shell\n```\n")
        create = os.path.join(folder, "create-features.md")
        with open(create, "w", encoding="utf-8") as handle:
            handle.write("## Create features\n\n### Chamfer\n\n#### Rules\n")
        problems = check(table, app, [modify, create])
    wanted = ["Rules\" 2 times", "no heading \"Shell\"", "listed twice", "names the command solid.gone"]
    missing = [w for w in wanted if not any(w in p for p in problems)]
    if missing or len(problems) != len(wanted):
        print("self-test: unexpected result:", file=sys.stderr)
        for problem in problems:
            print(f"  {problem}", file=sys.stderr)
        return 1
    print(f"self-test: ok, {len(problems)} planted bad rows found")
    return 0


def main(argv):
    if argv == ["--self-test"]:
        return self_test()
    if len(argv) < 3:
        print(__doc__, file=sys.stderr)
        return 2
    problems = check(argv[0], argv[1], argv[2:])
    for problem in problems:
        print(problem)
    return 1 if problems else 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
