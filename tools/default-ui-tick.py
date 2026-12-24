#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The UI test scripts on the test driver's default tick (mitcad#5993).

`MITCAD_TEST_STEP_MS=100`, twice the driver's default tick of 50 ms
(app/framework/TestDriver.hpp; 10 ms in a headless run), was copied from one
UI test script into the next without a reason. Every step and every poll of
a wait waits for the tick, so the copied value made each script slower. This
script removes it from the shell scripts of the UI tests (`tools/ui-*.sh`:
the tests, their libraries and the look scripts), so that they run on the
driver's default.

A script that really needs the slower tick keeps it with a comment that
names the tick, on the same line or in the comment lines directly above it:

    # The tick of 100 ms: the gesture's moves under load come too close
    # for the drag's timer otherwise.
    export MITCAD_TEST_STEP_MS=100

Such a line is left as it is. Run on the newest dev at a merge, like a
generated file (whatever a new branch brought along is removed too):

    tools/default-ui-tick.py            rewrite the scripts in place
    tools/default-ui-tick.py --check    list what would change; exit 1 if any
    tools/default-ui-tick.py --syntax   after rewriting, `bash -n` each
                                        changed script (a parse, no run)
    tools/default-ui-tick.py --self-test

A line that the rewrite cannot shorten safely (the assignment ends a
continued line, or its removal would leave an empty `then` or `do` block)
is named and left unchanged, and the run exits 1: give it a comment naming
the tick, or change it by hand.
"""

import argparse
import os
import re
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
ROOT = os.path.dirname(HERE)
PATTERN = re.compile(r"^ui-[A-Za-z0-9._-]+\.sh$")
TOKEN = "MITCAD_TEST_STEP_MS=100"
# The assignment as a word of its own (not MITCAD_TEST_STEP_MS=1000, not a
# variable's value).
ASSIGNMENT = re.compile(r"(?<![\w$={/.-])" + TOKEN + r"(?![\w.])")
REASON = re.compile(r"\btick", re.IGNORECASE)
OPENS_BLOCK = re.compile(r"(\bthen|\bdo|\belse|\{|\(\))\s*$")
CLOSES_BLOCK = re.compile(r"^\s*(fi|done|else|elif|\})\b")


def comment_of(line):
    """The comment of a shell line (after an unquoted `#` that starts a
    word), or None."""
    quote = None
    index = 0
    while index < len(line):
        char = line[index]
        if char == "\\" and quote != "'":
            index += 2
            continue
        if quote:
            if char == quote:
                quote = None
        elif char in "'\"":
            quote = char
        elif char == "#" and (index == 0 or line[index - 1] in " \t;"):
            return line[index:]
        index += 1
    return None


def code_of(line):
    comment = comment_of(line)
    return line if comment is None else line[:len(line) - len(comment)]


def has_reason(lines, index):
    """Whether the line, or the comment lines directly above it, give the
    tick's reason."""
    comment = comment_of(lines[index])
    if comment is not None and REASON.search(comment):
        return True
    above = index - 1
    while above >= 0 and lines[above].lstrip().startswith("#"):
        if REASON.search(lines[above]):
            return True
        above -= 1
    return False


def shorten(code):
    """The code of a line without the assignment(s)."""
    code = re.sub(ASSIGNMENT.pattern + r"[ \t]+(?=\S)", "", code)
    code = re.sub(r"[ \t]*" + ASSIGNMENT.pattern, "", code)
    return code


def is_empty(code):
    """Whether what remains of a line does nothing: blank, a bare `export`
    (or `local`), a bare continuation."""
    return re.fullmatch(r"\s*((export|local)\s*|\\\s*)?", code) is not None


def left_bare(code):
    """Whether a shortened line keeps an `export` or `local` without a name
    before more code (`export ;;` would print every variable)."""
    return re.search(r"\b(export|local)\s*($|[;&|)])", code) is not None


def rewrite(text, name="script"):
    """The text without the copied assignments, and the problems found
    (lines left unchanged that need a hand)."""
    lines = text.split("\n")
    out = []
    problems = []
    for index, line in enumerate(lines):
        code = code_of(line)
        if not ASSIGNMENT.search(code) or has_reason(lines, index):
            out.append(line)
            continue
        comment = line[len(code):]
        rest = shorten(code)
        if not is_empty(rest) and left_bare(rest):
            problems.append("%s:%d: %s" % (name, index + 1, line.strip()))
            out.append(line)
            continue
        if not is_empty(rest):
            out.append((rest.rstrip() + " " + comment) if comment else rest)
            continue
        if comment:
            out.append(re.match(r"\s*", line).group(0) + comment)
            continue
        previous = out[-1] if out else ""
        following = lines[index + 1] if index + 1 < len(lines) else ""
        ends_continued = not rest.rstrip().endswith("\\") and previous.rstrip().endswith("\\")
        empties_block = (OPENS_BLOCK.search(code_of(previous).rstrip())
                         and CLOSES_BLOCK.match(following))
        if ends_continued or empties_block:
            problems.append("%s:%d: %s" % (name, index + 1, line.strip()))
            out.append(line)
            continue
        # The whole line goes.
    return "\n".join(out), problems


def scripts(root):
    tools = os.path.join(root, "tools")
    return [os.path.join(tools, entry) for entry in sorted(os.listdir(tools)) if PATTERN.match(entry)]


def run(root, check, syntax):
    changed = []
    problems = []
    for path in scripts(root):
        with open(path, encoding="utf-8", newline="") as stream:
            text = stream.read()
        if TOKEN not in text:
            continue
        rel = os.path.relpath(path, root)
        new, found = rewrite(text, rel)
        problems += found
        if new == text:
            continue
        changed.append(rel)
        if not check:
            with open(path, "w", encoding="utf-8", newline="") as stream:
                stream.write(new)
    for problem in problems:
        print("needs a hand (a comment naming the tick, or a change by hand): " + problem)
    if check:
        for rel in changed:
            print("copied %s: %s" % (TOKEN, rel))
        print("%d script(s) with the copied tick" % len(changed))
        return 1 if changed or problems else 0
    print("%d script(s) on the driver's default tick" % len(changed))
    failed = 0
    if syntax:
        for rel in changed:
            result = subprocess.run(["bash", "-n", os.path.join(root, rel)], capture_output=True, text=True)
            if result.returncode != 0:
                failed += 1
                print("bash -n failed: %s\n%s" % (rel, result.stderr.rstrip()))
    return 1 if problems or failed else 0


# (name, before, after, problems): the forms the scripts use.
CASES = [
    ("alone", "a\nexport MITCAD_TEST_STEP_MS=100\nb\n", "a\nb\n", 0),
    ("indented alone", "f() {\n  x\n  export MITCAD_TEST_STEP_MS=100\n}\n", "f() {\n  x\n}\n", 0),
    ("after another", "export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100\n",
     "export MITCAD_TEST_WORK=$work\n", 0),
    ("between others", "export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100 MITCAD_LOG_PICKS=1\n",
     "export MITCAD_TEST_WORK=$work MITCAD_LOG_PICKS=1\n", 0),
    ("first of export", "export MITCAD_TEST_STEP_MS=100 MITCAD_LOG_PICKS=1\n", "export MITCAD_LOG_PICKS=1\n", 0),
    ("command prefix", "MITCAD_TEST_INPUT=$s MITCAD_TEST_STEP_MS=100 \\\n  ui_run_app x\n",
     "MITCAD_TEST_INPUT=$s \\\n  ui_run_app x\n", 0),
    ("before the command", "MITCAD_TEST_STEP_MS=100 ui_run_app x --open \"$f\"\n", "ui_run_app x --open \"$f\"\n", 0),
    ("continued line alone", "A=1 \\\n  MITCAD_TEST_STEP_MS=100 \\\n  ui_run_app x\n", "A=1 \\\n  ui_run_app x\n", 0),
    ("reason above", "# The tick of 100 ms: the drag's timer.\nexport MITCAD_TEST_STEP_MS=100\n",
     "# The tick of 100 ms: the drag's timer.\nexport MITCAD_TEST_STEP_MS=100\n", 0),
    ("reason two lines above", "# The slower tick: the moves under load\n# come too close.\nexport MITCAD_TEST_STEP_MS=100\n",
     "# The slower tick: the moves under load\n# come too close.\nexport MITCAD_TEST_STEP_MS=100\n", 0),
    ("reason on the line", "export MITCAD_TEST_STEP_MS=100 # the tick: an xdotool gesture\n",
     "export MITCAD_TEST_STEP_MS=100 # the tick: an xdotool gesture\n", 0),
    ("comment without a reason", "# The work folder.\nexport MITCAD_TEST_WORK=$w MITCAD_TEST_STEP_MS=100\n",
     "# The work folder.\nexport MITCAD_TEST_WORK=$w\n", 0),
    ("other comment kept", "export A=1 MITCAD_TEST_STEP_MS=100 # the folder\n", "export A=1 # the folder\n", 0),
    ("other values", "export MITCAD_TEST_STEP_MS=1000\nexport MITCAD_TEST_STEP_MS=70\nX=MITCAD_TEST_STEP_MS=100\n",
     "export MITCAD_TEST_STEP_MS=1000\nexport MITCAD_TEST_STEP_MS=70\nX=MITCAD_TEST_STEP_MS=100\n", 0),
    ("in a comment", "# with MITCAD_TEST_STEP_MS=100 once\n", "# with MITCAD_TEST_STEP_MS=100 once\n", 0),
    ("ends a continued line", "export A=1 \\\n  MITCAD_TEST_STEP_MS=100\nb\n",
     "export A=1 \\\n  MITCAD_TEST_STEP_MS=100\nb\n", 1),
    ("empties a block", "if x; then\n  export MITCAD_TEST_STEP_MS=100\nfi\n",
     "if x; then\n  export MITCAD_TEST_STEP_MS=100\nfi\n", 1),
    ("bare export before more", "a) export MITCAD_TEST_STEP_MS=100 ;;\n", "a) export MITCAD_TEST_STEP_MS=100 ;;\n", 1),
    ("export continued", "export MITCAD_TEST_STEP_MS=100 \\\n  A=1\n", "export \\\n  A=1\n", 0),
    ("quoted hash", "export A=\"#x\" MITCAD_TEST_STEP_MS=100\n", "export A=\"#x\"\n", 0),
    ("block keeps others","if x; then\n  export MITCAD_TEST_STEP_MS=100\n  y\nfi\n", "if x; then\n  y\nfi\n", 0),
]


def self_test():
    failures = 0
    for name, before, after, problems in CASES:
        got, found = rewrite(before, name)
        if got != after or len(found) != problems:
            failures += 1
            print("FAIL %s:\n%r\n%r (expected %r, %d problem(s), expected %d)"
                  % (name, before, got, after, len(found), problems))
        elif problems == 0 and rewrite(got, name)[0] != got:
            failures += 1
            print("FAIL %s: a second run changes the result" % name)
    print("self-test: %d case(s), %d failed" % (len(CASES), failures))
    return 1 if failures else 0


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--root", default=ROOT, help="the checkout (default: this script's)")
    parser.add_argument("--check", action="store_true", help="change nothing; exit 1 if a script would change")
    parser.add_argument("--syntax", action="store_true", help="bash -n each rewritten script")
    parser.add_argument("--self-test", action="store_true", help="the rewrite on fixed cases first")
    args = parser.parse_args()
    status = self_test() if args.self_test else 0
    return run(args.root, args.check, args.syntax) or status


if __name__ == "__main__":
    sys.exit(main())
