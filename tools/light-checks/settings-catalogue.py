#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Settings keys of the application without a class in the settings catalogue (mitcad#6395).

core.cloud's test every_settings_key_of_the_application_has_a_class
(core/cloud/src/tests/settings_catalogue.rs) reads the sources of app/ for
settings keys and fails on one without a row in
core/cloud/src/settings/catalogue.rs. This check is a text port of that
reading (`looks_like_a_key`, `constant`, `is_classified` and the loop of
the test have the same names here): a change there goes into both. The rows
are read from the catalogue and the test's NOT_SETTINGS from the test.

What counts as a key: a string literal `group/name` in a source that uses
QSettings, or anywhere when its group is one of the catalogue's; the value
of a constant named after a key, group or setting; and a group constant
with a name added to it.

  settings-catalogue.py [ROOT] [--base REF] [--files F...] [--all]

By default the keys without a class that the tree has and its merge base
with --base has not: a key the branch brought, or one whose row it took
away. A key the base itself lacks a row for is not the branch's finding.
--files: those in the given files; --all: every one. Run with `python3 -I`.
"""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "settings-catalogue"
CATALOGUE = "core/cloud/src/settings/catalogue.rs"
TEST = "core/cloud/src/tests/settings_catalogue.rs"
SUFFIXES = (".cpp", ".hpp", ".mm")
WRAPPERS = ("QStringLiteral(", "QLatin1String(")

# A string literal (kept) or a line comment of a Rust list.
RUST_TOKEN = re.compile(r'"((?:[^"\\]|\\.)*)"|//[^\n]*')
RULE = re.compile(r'\b(?:synced|restart|device|secret)\(((?:[^()"]|"(?:[^"\\]|\\.)*")*)\)')
KEY = re.compile(r"[a-z][A-Za-z0-9]*(?:/[A-Za-z0-9_%]+)+/*")
CONSTANT = re.compile(r"k[A-Z]")
CONSTANT_KINDS = ("Key", "Group", "Setting", "Array")
CONSTANT_VALUE = re.compile(r"[A-Za-z][A-Za-z0-9_\-/.]*")
ALPHANUMERIC = re.compile(r"[A-Za-z0-9]*")


def is_source(name):
    """A source of the application the test reads: no folder `tests`."""
    return name.startswith("app/") and name.endswith(SUFFIXES) and "tests" not in name.split("/")[:-1]


def rust_list(text, start, name):
    """The text of a Rust list constant between its brackets."""
    match = re.search(re.escape(start) + r"(.*?)^\];", text, re.DOTALL | re.MULTILINE)
    if not match:
        raise lclib.SetupError(f"{name}: no `{start}` found")
    return match.group(1)


def without_comments(text):
    return RUST_TOKEN.sub(lambda match: match.group() if match.group().startswith('"') else "", text)


class Catalogue:
    """The rows' keys and the literals that are no settings."""

    def __init__(self, catalogue, test):
        rows = without_comments(rust_list(catalogue, "pub const RULES: &[Rule] = &[", CATALOGUE))
        # A device's or secret's row has its key only; a synced one its
        # category, key and name.
        self.rules = []
        for call in RULE.finditer(rows):
            texts = [match.group(1) for match in RUST_TOKEN.finditer(call.group(1))]
            if len(texts) not in (1, 3):
                raise lclib.SetupError(f"{CATALOGUE}: a row that is not read: {call.group()}")
            self.rules.append(texts[0] if len(texts) == 1 else texts[1])
        if not self.rules:
            raise lclib.SetupError(f"{CATALOGUE}: no rows found")
        self.groups = {key.split("/")[0] for key in self.rules if "/" in key}
        listed = rust_list(test, "const NOT_SETTINGS: &[&str] = &[", TEST)
        self.not_settings = [match.group(1) for match in RUST_TOKEN.finditer(listed) if match.group(1) is not None]

    def rule(self, key):
        """Whether a row takes the key."""
        for rule in self.rules:
            if rule.endswith(("/", ".", "*")):
                prefix = rule.rstrip("*")
                if len(key) > len(prefix) and key.startswith(prefix):
                    return True
            elif key == rule:
                return True
        return False

    def is_classified(self, key):
        # A name filled in ("chat/api/%1/url") is judged by what is fixed.
        fixed = key.split("%")[0]
        if fixed.endswith("/"):
            return (self.rule(fixed + "x") or any(rule.startswith(fixed) for rule in self.rules)
                    or self.rule(fixed.rstrip("/")))
        return self.rule(fixed) or self.rule(fixed + "/x")

    def lacks(self, key):
        """Whether the key is a setting without a row."""
        if any(key == no or no.endswith("/") and key.startswith(no) for no in self.not_settings):
            return False
        return not self.is_classified(key)


def literals(line):
    """The string literals of a line, each with what stands before it."""
    at = 0
    while True:
        start = line.find('"', at)
        if start < 0:
            return
        end = start + 1
        while end < len(line) and line[end] != '"':
            end += 2 if line[end] == "\\" else 1
        if end >= len(line):
            return
        yield line[:start], line[start + 1:end]
        at = end + 1


def without_end(text, end):
    while text.endswith(end):
        text = text[:-len(end)]
    return text


def unwrapped(before):
    """What stands before a literal, without Qt's literal macros."""
    for wrapper in WRAPPERS:
        before = without_end(before, wrapper)
    return before.rstrip()


def looks_like_a_key(text):
    """`group/name`, perhaps deeper, perhaps a prefix ending in `/`."""
    return KEY.fullmatch(text) is not None


def constant(before):
    """The name of the constant a literal is the value of (`kOpenKey` of
    `const QString kOpenKey = QStringLiteral(`), or None."""
    before = unwrapped(before.rstrip())
    if not before.endswith("="):
        return None
    name = re.split(r"[ *]", without_end(before[:-1].rstrip(), "[]"))[-1]
    return name if CONSTANT.match(name) else None


def keys_of(text, groups):
    """{key: its first line} of a source."""
    uses_settings = "QSettings" in text
    prefixes = {}
    found = {}
    for number, line in enumerate(text.split("\n"), 1):
        line = line.strip()
        if '"' not in line or line.startswith(("//", "#")):
            continue
        for before, literal in literals(line):
            if looks_like_a_key(literal) and (uses_settings or literal.split("/")[0] in groups):
                found.setdefault(literal, number)
            if not uses_settings:
                continue
            name = constant(before)
            if name:
                if literal.endswith("/") and ALPHANUMERIC.fullmatch(literal[:-1]):
                    prefixes[name] = literal
                elif any(kind in name for kind in CONSTANT_KINDS) and CONSTANT_VALUE.fullmatch(literal):
                    found.setdefault(literal, number)
            # kGroup + QStringLiteral("name")
            added = unwrapped(before)
            if added.endswith("+"):
                name = re.split(r"[^A-Za-z0-9]", added[:-1].rstrip())[-1]
                if name in prefixes:
                    found.setdefault(prefixes[name] + literal, number)
    return found


def missing(texts, catalogue):
    """{key: [(file, line)]} of the settings keys without a row."""
    out = {}
    for name, text in sorted(texts.items()):
        for key, line in keys_of(text, catalogue.groups).items():
            if catalogue.lacks(key):
                out.setdefault(key, []).append((name, line))
    return out


def at_base(root, base, texts):
    """The keys without a row at the merge base: its sources (`texts` with
    the branch's changes taken back) against its own catalogue."""
    merge = lclib.merge_base(root, base)
    then = dict(texts)
    changed = lclib.git(root, "diff", "--name-only", "--no-renames", merge).splitlines()
    changed += lclib.git(root, "ls-files", "--others", "--exclude-standard").splitlines()
    there = set(lclib.git(root, "ls-tree", "-r", "--name-only", merge, "--", "app", CATALOGUE, TEST).splitlines())
    for name in filter(is_source, changed):
        then.pop(name, None)
        if name in there:
            then[name] = lclib.git(root, "show", f"{merge}:{name}")
    if CATALOGUE not in there or TEST not in there:
        return {}
    return missing(then, Catalogue(*(lclib.git(root, "show", f"{merge}:{name}") for name in (CATALOGUE, TEST))))


def main():
    args = lclib.parser(__doc__.split("\n")[0]).parse_args()
    selection = lclib.Selection(args)
    root = selection.root

    def every():
        return lclib.walk(root, "app", SUFFIXES) + [CATALOGUE, TEST]

    # A row the branch took away counts as well as a key it brought.
    chosen = selection.files(lambda name: is_source(name) or name in (CATALOGUE, TEST), every)
    if not chosen:
        print(f"{CHECK}: no source of the application to check")
        return 0
    for name in (CATALOGUE, TEST):
        if not os.path.isfile(os.path.join(root, name)):
            raise lclib.SetupError(f"no {name}")
    names = chosen if selection.mode == "files" else every()
    texts = {name: lclib.read_text(root, name) for name in names if is_source(name)}
    found = missing(texts, Catalogue(lclib.read_text(root, CATALOGUE), lclib.read_text(root, TEST)))
    if found and selection.mode == "changed":
        before = at_base(root, args.base, texts)
        found = {key: places for key, places in found.items() if key not in before}
        # The place the branch changed, when the key stands in several.
        for places in found.values():
            places.sort(key=lambda place: place[0] not in chosen)
    findings = [f"{places[0][0]}:{places[0][1]}: the settings key `{key}` has no class: a row in {CATALOGUE} (synced "
                f"with its name in app/cloud/SettingNames.cpp and its control in app/cloud/SettingLocks.cpp, device "
                f"or secret), or in NOT_SETTINGS of {TEST} when it is no setting"
                for key, places in sorted(found.items())]
    return lclib.report(CHECK, findings, "settings keys without a class in the settings catalogue")


if __name__ == "__main__":
    lclib.run(CHECK, main)
