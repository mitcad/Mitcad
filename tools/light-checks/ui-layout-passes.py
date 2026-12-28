#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""UI tests that read, after a loop over the layouts, what another run's pass left (mitcad#7620).

`ui_layout_pass "$layout" || continue` at the head of a loop over the
layouts makes one pass in each run: Floating in the test's own run, Docked
in its -docked twin (tools/ui-test-lib.sh). What the script reads after the
loop is then one pass' work, and a comparison of the two layouts, or a file
that the other pass made, is not there:

- an item of an array that the loop's body fills, `kept+=(…)`, beyond the
  items one pass adds: `${kept[1]}` where each pass adds one;
- an item under a layout's name, `${size[docked]}`, of an array the body
  fills by the loop's variable, `size[$layout]=…`;
- a file under a layout's name, "$work/docked-look.png", where the body
  names it by the variable, "$work/$layout-look.png", and nothing before
  the loop does.

  ui-layout-passes.py [ROOT] [--base REF] [--files F...] [--all]

The files: the changed tools/ui-*.sh, whole, or with --all every one. A line
under `if ui_layout_part …; then`, `if ui_layout_pass …; then` or in another
loop with ui_layout_pass belongs to a run that has the pass and is no
finding. Not seen: a pass that needs what the other one saved in a file of
the same name, a loop inside another loop, an array filled in a loop of the
body. Run with `python3 -I`.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "ui-layout-passes"
LOOP = re.compile(r"^for (\w+) in .*;\s*do\s*$")
INNER = re.compile(r"^\s*(?:for|while|until)\b.*\bdo\s*$")
GUARD = re.compile(r"^if ui_layout_(?:part|pass)\b.*;\s*then\s*$")
LAYOUT = r"(?:docked|floating)"
ITEM = re.compile(r"\$\{(\w+)\[([\"']?)(\w+)\2\](?!:?[-+])[^}]*\}")
# A word with a `/`, up to a blank or the end of its quotes.
PATH = re.compile(r"[^\s\"'`;|&<>()=]*/[^\s\"'`;|&<>()]*")
VARIABLE = re.compile(r"\$\{(\w+)[^}]*\}|\$(\w+)")
SAYS = re.compile(r"^\s*(?:echo|printf)\b")


def block_end(lines, first, word):
    """The line that closes the block begun at `first`, at its indentation."""
    indent = re.match(r"\s*", lines[first]).group(0)
    for at in range(first + 1, len(lines)):
        if re.match(re.escape(indent + word) + r"(?![\w-])", lines[at]):
            return at
    return len(lines)


def pass_loops(lines):
    """(first line, last line, variable) of each top-level loop that makes
    one pass in each run."""
    out = []
    for at, line in enumerate(lines):
        loop = LOOP.match(line)
        if not loop:
            continue
        end = block_end(lines, at, "done")
        head = re.compile(r"^\s*ui_layout_pass \"?\$\{?" + loop.group(1) + r"\}?\"? \|\| continue\s*$")
        if any(head.match(body) for body in lines[at + 1:end]):
            out.append((at, end, loop.group(1)))
    return out


def elements(text):
    """How many words an array's `( … )` has; None when its count is not in
    the text (an expansion outside quotes, "${other[@]}")."""
    count, inside, stack, at = 0, False, [], 0
    while at < len(text):
        c, top = text[at], stack[-1] if stack else ""
        if top != "'" and c == "\\":
            at += 2
            inside = True
            continue
        if top == "'":
            if c == "'":
                stack.pop()
        elif text.startswith("$(", at):
            if not stack:
                return None
            stack.append("(")
            at += 1
        elif c == "'" and top != '"':
            stack.append(c)
        elif c == '"':
            if top == '"':
                stack.pop()
            else:
                stack.append(c)
        elif top == "(" and c in "()":
            if c == "(":
                stack.append(c)
            else:
                stack.pop()
        elif not stack and c in "$*?{`":
            return None
        if text.startswith("[@]", at):
            return None
        blank = not stack and c.isspace()
        if inside and blank:
            count += 1
        inside = not blank
        at += 1
    return None if stack else count + inside


def added_items(lines, first, end):
    """{array: the most items one pass adds}, for the arrays that are empty
    before the loop or made in it and filled by the body's own lines."""
    count, unknown = {}, set()
    inner = [(at, block_end(lines, at, "done")) for at in range(first + 1, end) if INNER.match(lines[at])]
    for at in range(first + 1, end):
        for name in re.findall(r"\b(\w+)\+=\(", lines[at]):
            whole = re.match(r"^\s*" + name + r"\+=\((.*)\)\s*(?:#.*)?$", lines[at])
            items = elements(whole.group(1)) if whole else None
            if items is None or any(start < at < stop for start, stop in inner):
                unknown.add(name)
            else:
                count[name] = count.get(name, 0) + items
    for name in list(count):
        made = [line for line in lines[:end] if re.search(r"\b" + name + r"(?:\+?=|\[)", line)
                and not re.search(r"\b" + name + r"\+=\(", line) and not line.lstrip().startswith("#")]
        if not made or any(not re.search(r"\b" + name + r"=\(\s*\)", line) for line in made):
            unknown.add(name)
    return {name: items for name, items in count.items() if name not in unknown}


def file_forms(lines, first, end, variable):
    """[(form, pattern)] of the files that the body names by the loop's
    variable and nothing before the loop names."""
    out = {}
    for line in lines[first + 1:end]:
        if line.lstrip().startswith("#") or SAYS.match(line):
            continue
        for word in PATH.findall(line):
            if word.startswith("-") or "://" in word:
                continue
            pattern, at, named = "", 0, False
            for found in VARIABLE.finditer(word):
                pattern += re.escape(word[at:found.start()])
                own = (found.group(1) or found.group(2)) == variable
                named |= own
                pattern += LAYOUT if own else r"[^\s\"']+"
                at = found.end()
            if named:
                out[word] = re.compile(pattern + re.escape(word[at:]) + r"$")
    before = [word for line in lines[:first] if not line.lstrip().startswith("#") for word in PATH.findall(line)]
    looped = [re.sub(r"\$\{?(?:layout|chrome|mode)\}?", "docked", word) for word in before]
    return [(form, pattern) for form, pattern in out.items()
            if not any(pattern.match(word) for word in before + looped)]


def findings_of(text):
    """(line number, what is wrong), in the script's order."""
    if "ui_layout_pass" not in text:
        return []
    lines, out = text.split("\n"), set()
    loops = pass_loops(lines)
    guarded = set()
    for first, end, _ in loops:
        guarded.update(range(first, end + 1))
    for at, line in enumerate(lines):
        if GUARD.match(line):
            guarded.update(range(at, block_end(lines, at, "fi") + 1))
    for first, end, variable in loops:
        added = added_items(lines, first, end)
        body = "\n".join(lines[first + 1:end])
        by_layout = set(re.findall(r"\b(\w+)\[[\"']?\$\{?" + variable + r"\}?[\"']?\]\+?=", body))
        by_layout -= {name for name in by_layout if re.search(r"\b" + name + r"(?:=\([^)\n]*\S|\[" + LAYOUT + r"\]=)",
                                                               "\n".join(lines[:first]))}
        forms = file_forms(lines, first, end, variable)
        for at in range(end + 1, len(lines)):
            line = lines[at]
            if at in guarded or line.lstrip().startswith("#"):
                continue
            for name, _, item in ITEM.findall(line):
                if name in added and item.isdigit() and int(item) >= added[name]:
                    out.add((at + 1, f"${{{name}[{item}]}}: each run makes one pass of the loop at line {first + 1}, "
                                     f"which adds {added[name]} item(s) to it"))
                elif name in by_layout and re.fullmatch(LAYOUT, item):
                    out.add((at + 1, f"${{{name}[{item}]}}: each run makes one pass of the loop at line {first + 1}, "
                                     f"so the other layout's item is not there"))
            if SAYS.match(line):
                continue
            for word in PATH.findall(line):
                if re.search(LAYOUT, word) and any(pattern.match(word) for _, pattern in forms):
                    out.add((at + 1, f"{word}: each run makes one pass of the loop at line {first + 1}, "
                                     f"so the other layout's file is not there, or an earlier run's"))
    return sorted(out)


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    files = selection.files(lambda name: re.fullmatch(r"tools/ui-[^/]*\.sh", name),
                            lambda: lclib.walk(selection.root, "tools", (".sh",)))
    findings = [f"{name}:{number}: {what}; make, keep and read it within one pass, or read it under "
                f"`if ui_layout_part docked; then`"
                for name in files for number, what in findings_of(lclib.read_text(selection.root, name))]
    return lclib.report(CHECK, findings, "UI tests that read what more than one layout's pass left")


if __name__ == "__main__":
    lclib.run(CHECK, main)
