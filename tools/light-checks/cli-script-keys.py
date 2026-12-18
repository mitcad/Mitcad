#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""CLI test scripts' commands carry only keys their command reads (mitcad#5410).

A command script (`mitcad-cli run`, core/model-api/src/script.rs) is a JSON
array of steps. A command step (`{"cmd": ...}`) is read by its command's
serde variant, a preview (`{"preview": {"cmd": ...}}`) by the preview's own
enum (`PreviewCommand`, which takes no `uid`, for one); both refuse a key
they do not know, and the test fails only when it runs (bundle-dev-1001: a
`uid` on a `preview` step). This check reads the steps of the scripts and
the command enums of the Rust sources (tools/light-checks/rustscan.py) and
names each key no variant of that command reads. A command whose variant
takes any key (an enum without `deny_unknown_fields`, a flattened field, a
struct it cannot find) and a command it does not find are not checked;
nor are the commands of `{"expect": {"command": ...}}`, which are to be
refused.

  cli-script-keys.py [ROOT] [--base REF] [--files F...] [--all]

The files: the changed `.json` files under tools/ that are scripts (a JSON
array of steps: the CLI tests' tools/cli/tests/, the UI tests' setups in
tools/ui-scripts/, the libraries' scripts), every one of them when the
branch changed a Rust source the command enums are read from, or with
--all every one. Run with `python3 -I`.
"""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402
import rustscan  # noqa: E402

CHECK = "cli-script-keys"


def is_script_path(name):
    return name.startswith("tools/") and name.endswith(".json")


def is_enum_source(name):
    return name.endswith(".rs") and name.startswith(tuple(folder + "/" for folder in rustscan.FOLDERS))


def step_lines(text):
    """The line (from 1) of each top-level step of a JSON array, in order:
    where each element's text starts."""
    lines = []
    depth = 0
    in_string = False
    escaped = False
    # Whether the next character that is not blank starts an element.
    starts = False
    line = 1
    for c in text:
        if c == "\n":
            line += 1
        if in_string:
            if escaped:
                escaped = False
            elif c == "\\":
                escaped = True
            elif c == '"':
                in_string = False
            continue
        if depth == 1 and starts and not c.isspace() and c not in ",]":
            lines.append(line)
            starts = False
        if c == '"':
            in_string = True
        elif c in "[{":
            depth += 1
            if depth == 1:
                starts = True
        elif c in "]}":
            depth -= 1
        elif c == "," and depth == 1:
            starts = True
    return lines


def unknown_keys(command, variants):
    """The keys of a command object no variant reads; None when the command
    is unchecked (unknown, or a variant takes any key)."""
    if not variants or any(variant.open for variant in variants):
        return None
    known = {"cmd"}
    for variant in variants:
        known |= variant.keys
    return sorted(key for key in command if key not in known)


def check_script(name, text, every, preview):
    findings = []
    try:
        steps = json.loads(text)
    except ValueError:
        return findings
    if not isinstance(steps, list):
        return findings
    lines = step_lines(text)
    for index, step in enumerate(steps):
        line = lines[index] if index < len(lines) else 1
        if not isinstance(step, dict):
            continue
        if isinstance(step.get("cmd"), str):
            command, table, what = step, every, "command"
        elif isinstance(step.get("preview"), dict) and "cmd" not in step:
            command, table, what = step["preview"], preview, "preview of"
        else:
            continue
        cmd = command.get("cmd")
        if not isinstance(cmd, str):
            continue
        unknown = unknown_keys(command, table.get(cmd))
        if unknown:
            variant = table[cmd][0]
            findings.append(
                f"{name}:{line}: steps[{index}]: the {what} {cmd} takes no "
                + ", ".join(f"`{key}`" for key in unknown)
                + f" (its fields: {variant.path}, {variant.enum})")
    return findings


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    root = selection.root
    def every_script():
        return lclib.walk(root, "tools", (".json",))

    files = selection.files(is_script_path, every_script)
    if selection.mode == "changed" and selection.files(is_enum_source):
        # A field renamed or dropped: every script is read again.
        files = every_script()
    if not files:
        print(f"{CHECK}: no CLI script to check")
        return 0
    if not os.path.isdir(os.path.join(root, "core/model-api/src")):
        raise lclib.SetupError("no core/model-api/src in the worktree")
    every, preview = rustscan.commands(root)
    if not every:
        raise lclib.SetupError("no command enum found in core/model-api/src")
    findings = []
    for name in files:
        findings += check_script(name, lclib.read_text(root, name), every, preview)
    return lclib.report(CHECK, findings, "keys a command refuses; take them out or use the command's own field")


if __name__ == "__main__":
    lclib.run(CHECK, main)
