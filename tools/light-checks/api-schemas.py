#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Every command an external client may run has its JSON Schema, and a branch that changes a command's fields changes its schema too (mitcad#5807).

core.model.api's tests in core/model-tests/api/src/mcp_schema_tests.rs
failed in bundle checks: `every_permitted_command_has_a_schema` seven
times, `the_schemas_agree_with_the_fields_the_api_reads` (the drift
test) seventeen, nearly always a field added to a command and not to its
schema. The first reads only tables and is ported here as a text
comparison; the second probes the built API, so only its slip is looked
for, as a warning:

- schemas (findings): each command of class Model (or a model form) in
  COMMANDS of core/model-api/src/classes.rs has a schema: its name in
  COMMANDS of core/mcp/src/schemas.rs or of a family's module in
  core/mcp/src/schemas/ that FAMILIES of schemas.rs names. The test's
  WITHOUT_SCHEMA names a command once, with its reason, only a permitted
  one and never one with a schema; as the test's last loop, a listed
  command needs a schema too. Every command with a schema has its arm
  (`"name" => ...`) in a `spec` (core/mcp's
  `every_listed_command_has_a_schema_and_its_examples_name_it`).
- fields (warnings, only on a branch's changes): a permitted command with a
  schema whose fields (as rustscan.py reads the command enums of
  core/model-api, core/model and core/model-base) the branch changed while
  it did not change the file of its schema; or, when it did and the arm
  writes `"properties": {...}` as a literal object, a field the branch
  added that the arm does not name, or one it took away that the arm
  still names.

  api-schemas.py [ROOT] [--base REF] [--files F...] [--all] [--ref REV]

By default the branch's changes since its merge base with --base; the
schemas part runs when classes.rs, schemas.rs, a file of schemas/ or the
test changed, the fields part when a Rust source of the command enums
changed. --files and --all run the schemas part on the tree as it is.
--ref REV reads REV's tree from git instead of the worktree (a branch tip
or a bundle's merge, without its checkout), against its merge base with
--base. Run with `python3 -I`.
"""

import os
import re
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import apinames  # noqa: E402
import lclib  # noqa: E402
import rustscan  # noqa: E402

CHECK = "api-schemas"
SCHEMAS = "core/mcp/src/schemas.rs"
FAMILY_DIR = "core/mcp/src/schemas"
TESTS = "core/model-tests/api/src/mcp_schema_tests.rs"
DRIFT_TEST = "the_schemas_agree_with_the_fields_the_api_reads"


def git_blobs(root, rev, names):
    """{name: text} of the files of `rev` (those git has; `git cat-file
    --batch`, one process for all)."""
    names = list(names)
    if not names:
        return {}
    data = "".join(f"{rev}:{name}\n" for name in names).encode("utf-8")
    result = subprocess.run(["git", "-C", root, "cat-file", "--batch"], input=data, capture_output=True)
    if result.returncode != 0:
        raise lclib.SetupError(f"git cat-file --batch: {result.stderr.decode('utf-8', 'replace').strip()}")
    out = {}
    buffer = result.stdout
    at = 0
    for name in names:
        end = buffer.index(b"\n", at)
        header = buffer[at:end].decode("utf-8", "replace")
        at = end + 1
        if header.endswith(" missing") or header.endswith(" ambiguous"):
            continue
        _, kind, size = header.rsplit(" ", 2)
        size = int(size)
        if kind == "blob":
            out[name] = buffer[at:at + size].decode("utf-8", "replace")
        at += size + 1
    return out


class Tree:
    """The files of the worktree as they are, or of a revision as git has
    them (`rev`)."""

    def __init__(self, root, rev=None):
        self.root = root
        self.rev = rev

    def names(self, folder, suffix):
        if self.rev is None:
            return lclib.walk(self.root, folder, (suffix,))
        listed = lclib.git(self.root, "ls-tree", "-r", "--name-only", self.rev, "--", folder)
        return sorted(name for name in listed.splitlines() if name.endswith(suffix))

    def read_many(self, names):
        if self.rev is not None:
            return git_blobs(self.root, self.rev, names)
        out = {}
        for name in names:
            if os.path.isfile(os.path.join(self.root, name)):
                out[name] = lclib.read_text(self.root, name)
        return out

    def read(self, name):
        return self.read_many([name]).get(name)


def changed_names(root, merge, rev):
    """The files (also deleted ones) that differ between the merge base and
    `rev`, or the worktree with its untracked files."""
    if rev is not None:
        return set(lclib.git(root, "diff", "--name-only", merge, rev).splitlines())
    names = set(lclib.git(root, "diff", "--name-only", merge).splitlines())
    names.update(lclib.git(root, "ls-files", "--others", "--exclude-standard").splitlines())
    return {name for name in names if name}


def line_at(text, offset):
    return text.count("\n", 0, offset) + 1


def string_list(text, pattern):
    """The string literals of the first `pattern` block (its group 1) with
    their lines; None when there is no such block."""
    match = re.search(pattern, text, re.S)
    if not match:
        return None
    block = match.group(1)
    out = []
    after = 0
    for kind, value in rustscan.tokens(block):
        if kind != "str":
            continue
        found = block.find(f'"{value}"', after)
        if found >= 0:
            after = found + 1
        out.append((value, line_at(text, match.start(1) + max(found, 0))))
    return out


COMMANDS_BLOCK = r"const COMMANDS: &\[&(?:'static )?str\] = &\[(.*?)\];"
FAMILIES_BLOCK = r"const FAMILIES: &\[Family\] = &\[(.*?)\];"
WITHOUT_BLOCK = r"const WITHOUT_SCHEMA: [^=]*= &\[(.*?)\];"


def arms(text):
    """{command: (keys, literal)} of every match arm with string patterns
    (`"a" | "b" => ...`) in a file: the keys its expression writes (the
    string literals followed by `:`, at any depth) and whether it writes
    `"properties": {` as a literal object (not a value built elsewhere)."""
    toks = rustscan.tokens(text)
    out = {}
    count = len(toks)
    i = 0
    while i < count:
        if toks[i][0] != "str":
            i += 1
            continue
        names = [toks[i][1]]
        k = i + 1
        while k + 1 < count and toks[k] == ("p", "|") and toks[k + 1][0] == "str":
            names.append(toks[k + 1][1])
            k += 2
        if k >= count or toks[k] != ("p", "=>"):
            i += 1
            continue
        end = k + 1
        # A block arm (`=> { ... }`) ends at its brace, with no comma.
        block = end < count and toks[end] == ("p", "{")
        while end < count:
            if block and end > k + 1:
                break
            kind, value = toks[end]
            if kind == "p" and value in rustscan.OPEN:
                end = rustscan.matching(toks, end) + 1
                continue
            if kind == "p" and value in (",", ")", "]", "}"):
                break
            end += 1
        keys = {toks[j][1] for j in range(k + 1, end - 1) if toks[j][0] == "str" and toks[j + 1] == ("p", ":")}
        literal = any(toks[j] == ("str", "properties") and toks[j + 1] == ("p", ":") and toks[j + 2] == ("p", "{")
                      for j in range(k + 1, end - 2))
        for name in names:
            out.setdefault(name, (keys, literal))
        i = end
    return out


class Schemas:
    """The commands with a JSON Schema in core/mcp, as schemas.rs and its
    families' modules list them, and their spec arms."""

    def __init__(self, tree):
        text = tree.read(SCHEMAS)
        if text is None:
            raise lclib.SetupError(f"no {SCHEMAS}")
        self.files = {SCHEMAS: text}
        self.files.update(tree.read_many(tree.names(FAMILY_DIR, ".rs")))
        families = re.search(FAMILIES_BLOCK, text, re.S)
        if not families:
            raise lclib.SetupError(f"no FAMILIES in {SCHEMAS}")
        registered = set(re.findall(r"\(\s*(\w+)::COMMANDS\s*,", families.group(1)))
        own = string_list(text, COMMANDS_BLOCK)
        if own is None:
            raise lclib.SetupError(f"no COMMANDS in {SCHEMAS}")
        # command -> (file, line): with a schema; in a module FAMILIES does
        # not name (no schema).
        self.listed = {}
        self.unregistered = {}
        for name, line in own:
            self.listed.setdefault(name, (SCHEMAS, line))
        for rel in sorted(self.files):
            if rel == SCHEMAS:
                continue
            inner = rel[len(FAMILY_DIR) + 1:-len(".rs")]
            module = inner[:-len("/mod")] if inner.endswith("/mod") else inner
            target = self.listed if module in registered else self.unregistered
            for name, line in string_list(self.files[rel], COMMANDS_BLOCK) or []:
                target.setdefault(name, (rel, line))
        # command -> (file, keys, literal) of its spec arm (`arms`).
        self.arms = {}
        for rel in [SCHEMAS] + sorted(name for name in self.files if name != SCHEMAS):
            for name, (keys, literal) in arms(self.files[rel]).items():
                self.arms.setdefault(name, (rel, keys, literal))


def without_schema(text):
    """WITHOUT_SCHEMA of the drift test: [(name, reason, line)]."""
    if text is None:
        return []
    match = re.search(WITHOUT_BLOCK, text, re.S)
    if not match:
        return []
    toks = rustscan.tokens(match.group(1))
    out = []
    after = 0
    i = 0
    while i + 2 < len(toks):
        if toks[i] == ("p", "(") and toks[i + 1][0] == "str" and toks[i + 2] == ("p", ","):
            close = rustscan.matching(toks, i)
            reason = "".join(value for kind, value in toks[i + 3:close] if kind == "str")
            name = toks[i + 1][1]
            found = match.group(1).find(f'"{name}"', after)
            if found >= 0:
                after = found + 1
            out.append((name, reason, line_at(text, match.start(1) + max(found, 0))))
            i = close + 1
        else:
            i += 1
    return out


def check_schemas(schemas, permitted, tests_text):
    findings = []
    listed = without_schema(tests_text)
    names = set()
    for name, reason, line in listed:
        where = f"{TESTS}:{line}: WITHOUT_SCHEMA {name}"
        if name in names:
            findings.append(f"{where}: listed a second time")
        names.add(name)
        if not reason:
            findings.append(f"{where}: listed without its reason")
    permitted_names = {name for name, _ in permitted}
    for name, line in permitted:
        where = f"{apinames.CLASSES}:{line}: command {name}"
        if name in schemas.listed:
            if name in names:
                findings.append(f"{where}: has a schema ({schemas.listed[name][0]}) and is listed in "
                                f"WITHOUT_SCHEMA of {TESTS}; take it off that list")
            continue
        if name in schemas.unregistered:
            rel = schemas.unregistered[name][0]
            module = os.path.splitext(os.path.basename(rel))[0]
            findings.append(f"{where}: no schema: its name is in COMMANDS of {rel}, which FAMILIES of {SCHEMAS} "
                            f"does not name; append ({module}::COMMANDS, {module}::spec) at the end of FAMILIES")
        elif name in names:
            findings.append(f"{where}: no schema; WITHOUT_SCHEMA of {TESTS} lists it, but its test wants a "
                            "schema for every permitted command")
        else:
            findings.append(f"{where}: an external command (class Model) without a JSON Schema: append it to "
                            f"COMMANDS of its family's module in {FAMILY_DIR}/ (a new module registered at the "
                            f"end of FAMILIES of {SCHEMAS}) with its arm in that module's spec; the test "
                            "every_permitted_command_has_a_schema fails without it")
    for name, _, line in listed:
        if name not in permitted_names:
            findings.append(f"{TESTS}:{line}: WITHOUT_SCHEMA {name}: not a command MCP permits "
                            f"(class Model in {apinames.CLASSES})")
    for name, (rel, line) in sorted(schemas.listed.items(), key=lambda item: item[1]):
        if name not in schemas.arms:
            findings.append(f"{rel}:{line}: command {name}: listed with a schema but no spec arm "
                            f"(\"{name}\" => json!({{...}})) gives it")
    return findings


def api_commands(source):
    """name -> (keys, open, file, line) of the model API's commands (the
    preview's own enum left out); a name in several enums has their keys
    together."""
    out = {}
    for variant in source.enums("cmd"):
        if variant.enum == "PreviewCommand":
            continue
        keys, open_, path, line = out.get(variant.name, (set(), False, variant.path, variant.line))
        out[variant.name] = (keys | variant.keys, open_ or variant.open, path, line)
    return out


def rust_sources(tree):
    names = []
    for folder in rustscan.FOLDERS:
        names += tree.names(folder, ".rs")
    return tree.read_many(names)


def rust_file(name):
    return name.endswith(".rs") and name.startswith(tuple(folder + "/" for folder in rustscan.FOLDERS))


def check_fields(root, tree, merge, changed, schemas, permitted):
    head_files = rust_sources(tree)
    head = rustscan.Source.of(head_files)
    head_commands = api_commands(head)
    base_files = dict(head_files)
    touched = sorted(name for name in changed if rust_file(name))
    old = git_blobs(root, merge, touched)
    for name in touched:
        if name in old:
            base_files[name] = old[name]
        else:
            base_files.pop(name, None)
    base_commands = api_commands(rustscan.Source.of(base_files, share=head))
    warnings = []
    for name, _ in permitted:
        if name not in schemas.listed or name not in head_commands:
            continue
        keys, open_, path, line = head_commands[name]
        before = base_commands.get(name)
        if open_ or (before is not None and before[1]):
            continue
        old_keys = before[0] if before is not None else set()
        added = sorted(keys - old_keys)
        removed = sorted(old_keys - keys) if before is not None else []
        if not added and not removed:
            continue
        change = ", ".join([f"+{key}" for key in added] + [f"-{key}" for key in removed])
        schema_file = schemas.listed[name][0]
        arm_file, arm_keys, literal = schemas.arms.get(name, (schema_file, set(), False))
        where = f"{path}:{line}: warning: command {name}"
        if before is not None and schema_file not in changed and arm_file not in changed:
            warnings.append(f"{where}: the branch changed its fields ({change}) but not its JSON Schema in "
                            f"{arm_file}; the drift test {DRIFT_TEST} compares them")
            continue
        # Only an arm that writes its properties as a literal object is
        # compared, and only when it names a field the branch kept (or, for
        # a new command, any).
        kept = keys - set(added)
        if not literal or not (kept or keys) & arm_keys:
            continue
        missing = [key for key in added if key not in arm_keys]
        stale = [key for key in removed if key in arm_keys]
        if missing:
            warnings.append(f"{where}: the branch added the field(s) {', '.join(missing)}, which its JSON Schema's "
                            f"arm in {arm_file} does not name; the drift test {DRIFT_TEST} compares them")
        if stale:
            warnings.append(f"{where}: the branch took away the field(s) {', '.join(stale)}, which its JSON Schema's "
                            f"arm in {arm_file} still names; the drift test {DRIFT_TEST} compares them")
    return warnings


def schema_file(name):
    return name in (apinames.CLASSES, SCHEMAS, TESTS) or name.startswith(FAMILY_DIR + "/")


def main():
    parser = lclib.parser(__doc__.split("\n")[0])
    parser.add_argument("--ref", help="read this revision's tree from git, not the worktree's files")
    args = parser.parse_args()
    if args.ref and (args.all or args.files):
        parser.error("--ref reads a revision's changes; not with --all or --files")
    root = os.path.abspath(args.root)
    tree = Tree(root, args.ref)
    merge = None
    if args.all:
        changed = None
    elif args.files:
        changed = {name.replace(os.sep, "/") for name in args.files}
    else:
        merge = lclib.git(root, "merge-base", args.ref, args.base).strip() if args.ref else lclib.merge_base(root, args.base)
        changed = changed_names(root, merge, args.ref)
    run_schemas = changed is None or any(schema_file(name) for name in changed)
    run_fields = merge is not None and any(rust_file(name) for name in changed)
    if not run_schemas and not run_fields:
        print(f"{CHECK}: neither the commands' Rust sources nor their schemas changed")
        return 0
    classes = tree.read(apinames.CLASSES)
    if classes is None:
        raise lclib.SetupError(f"no {apinames.CLASSES}")
    permitted, _ = apinames.external(root, classes)
    schemas = Schemas(tree)
    findings = check_schemas(schemas, permitted, tree.read(TESTS)) if run_schemas else []
    warnings = check_fields(root, tree, merge, changed, schemas, permitted) if run_fields else []
    return lclib.report(CHECK, findings, "permitted commands and their JSON Schemas", warnings)


if __name__ == "__main__":
    lclib.run(CHECK, main)
