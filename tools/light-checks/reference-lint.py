#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The model API reference keeps what `model_reference` and its links need (mitcad#5410).

The reference is in the topic files `core/model-api/src/reference/*.md`
(tools/reference-move/topics.tsv gives their order); core/mcp embeds them
and its tests check what agents get. These parts read the same files with
a port of core/mcp/src/reference.rs (tools/light-checks/reflint.py), in
seconds and without a build:

- sections: every section name the MCP tools' descriptions and schemas
  name (`{"section": "..."}` in core/mcp/src/catalog.rs, schemas.rs and
  schemas/*.rs) finds a heading (bundle-dev-1005: a section name no moved
  heading carried);
- links: every Markdown link into the reference (`reference/<topic>.md#x`,
  and within the reference `<topic>.md#x` or `#x`) names an existing file
  and one of its headings, slugged as GitHub slugs them
  (tools/reference-move/reflib.py); a link into the old files
  `commands.md`, `commands-2.md`, `commands-3.md`, gone since mitcad#5290,
  never resolves
  (bundle-dev-1012);
- sizes: every level-3 section and every feature type's section is at
  most core/mcp's LIMIT (64 KiB), which a feature answer and a section
  answer give whole; and the contents' outline of the level-2 and level-3
  headings fits its cut, LIMIT less the guides' and the schemas' share
  (bundle-dev-1012: the sketch definition grew past the limit). Level-2
  sections are larger by design and answered in brief or in parts;
- commands: every command an external client may run
  (core/model-api/src/classes.rs) gets an entry as `model_reference
  {"command": ...}` gives it with those names permitted: its table rows,
  or a section that shows it in an example (`"cmd": "<name>"`) or names it
  in backticks, not cut (bundle-dev-1012: examples written `{"cmd":"x"}`
  in a section that did not otherwise name the command).

  reference-lint.py [ROOT] [--base REF] [--files F...] [--all] [--parts P,...]

The branch's check runs when it changed the reference, core/mcp/src,
classes.rs, the feature types or tools/reference-move; links then reads
every text file when a topic file changed (a heading renamed), else the
changed ones. --all runs every part on the whole tree. Run with
`python3 -I`.
"""

import json
import os
import re
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(1, os.path.join(os.path.dirname(HERE), "reference-move"))

import apinames  # noqa: E402
import lclib  # noqa: E402
import reflib  # noqa: E402  (its heading and anchor code)
import reflint  # noqa: E402

CHECK = "reference-lint"
PARTS = ("sections", "links", "sizes", "commands")
REFERENCE = reflint.REFERENCE + "/"
OLD_FILES = ("commands.md", "commands-2.md", "commands-3.md")
TEXT_SUFFIXES = (".md", ".rs", ".cpp", ".hpp", ".h", ".mm", ".py", ".sh", ".ps1", ".cmake", ".txt")
SKIP_FOLDERS = ("build", "third_party")
RELEVANT = re.compile(
    r"^(core/model-api/src/reference/|core/mcp/src/|core/model-api/src/classes\.rs$"
    r"|core/model/src/features/|tools/reference-move/)")


def line_at(text, offset):
    return text.count("\n", 0, offset) + 1


# ---------------------------------------------------------------- sections

def section_names(text):
    """reference_files_tests.rs `section_names`: (name, offset) of
    `"section": "<name>"`, escaped in a string or not."""
    names = []
    for key, quote in (('\\"section\\": \\"', '\\"'), ('"section": "', '"')):
        start = 0
        while True:
            at = text.find(key, start)
            if at < 0:
                break
            start = at + len(key)
            end = text.find(quote, start)
            if end >= 0:
                name = text[start:end]
                if "{" not in name and "\\" not in name:
                    names.append((name, at))
    return names


def check_sections(root, view):
    files = ["core/mcp/src/catalog.rs", "core/mcp/src/schemas.rs"]
    files += lclib.walk(root, "core/mcp/src/schemas", (".rs",))
    findings = []
    seen = set()
    for name in files:
        path = os.path.join(root, name)
        if not os.path.isfile(path):
            continue
        text = lclib.read_text(root, name)
        for section, offset in section_names(text):
            if section in seen or view.find_sections(section):
                seen.add(section)
                continue
            findings.append(f"{name}:{line_at(text, offset)}: model_reference section \"{section}\": "
                            "no heading of the reference carries it (name a heading as the topic file has it)")
    return findings


# ------------------------------------------------------------------- links

def text_files(root):
    out = []
    for current, dirs, files in os.walk(root):
        rel = os.path.relpath(current, root)
        dirs[:] = sorted(d for d in dirs if not d.startswith(".") and d not in ("target", "node_modules")
                         and not (rel == "." and d in SKIP_FOLDERS))
        for name in files:
            if name.endswith(TEXT_SUFFIXES):
                path = os.path.join(current, name)
                try:
                    if os.path.getsize(path) < 4_000_000:
                        out.append(os.path.relpath(path, root).replace(os.sep, "/"))
                except OSError:
                    pass
    return sorted(out)


def file_anchors(path, cache):
    if path not in cache:
        try:
            with open(path, encoding="utf-8") as handle:
                doc = reflib.Doc(handle.read())
            cache[path] = set(reflib.anchors(h.title for h in doc.headings))
        except OSError:
            cache[path] = None
    return cache[path]


def check_links(root, names):
    """reference_files_tests.rs `every_link_to_a_heading_of_the_reference_resolves`."""
    source = os.path.join(root, "core/model-api/src")
    cache = {}
    findings = []
    for name in names:
        try:
            text = lclib.read_text(root, name)
        except OSError:
            continue
        if "](" not in text:
            continue
        in_reference = os.path.dirname(name) + "/" == REFERENCE
        start = 0
        while True:
            at = text.find("](", start)
            if at < 0:
                break
            start = at + 2
            end = start
            while end < len(text) and text[end] not in ")(" and not text[end].isspace():
                end += 1
            url = text[start:end]
            if "#" not in url:
                continue
            target, anchor = url.split("#", 1)
            last = target.rsplit("/", 1)[-1]
            old = last in OLD_FILES
            topic = target.endswith(".md") and ("reference/" in target or (in_reference and "/" not in target))
            if not (old or topic or (not target and in_reference)):
                continue
            path = os.path.join(root, name) if not target else os.path.normpath(
                os.path.join(root, os.path.dirname(name), target))
            if not path.startswith(source + os.sep):
                continue
            anchors = file_anchors(path, cache)
            if anchors is not None and anchor in anchors:
                continue
            where = f"{name}:{line_at(text, at)}: {url}: "
            if old:
                findings.append(where + "a link into the old reference stub; link the heading in its topic file")
            elif anchors is None:
                findings.append(where + "no such file of the reference")
            else:
                findings.append(where + "no heading of that file has this anchor (a heading renamed or moved: "
                                "its links too)")
    return findings


# ------------------------------------------------------------------- sizes

def guides_size(root):
    """The bytes of `crate::guide::guides()` as JSON: each SKILL.md index
    line `- [id](references/id.md): when`."""
    path = os.path.join(root, "core/mcp/guide/mitcad-modeling/SKILL.md")
    if not os.path.isfile(path):
        return 0
    with open(path, encoding="utf-8") as handle:
        text = handle.read()
    body = text.split("\n---", 2)[-1] if text.startswith("---") else text
    entries = []
    for line in body.split("\n"):
        match = re.match(r"- \[([^\]]+)\]\(references/([^)]+)\.md\)\s*:\s*(.*)$", line.strip())
        if match and match.group(1) == match.group(2):
            entries.append({"id": match.group(1), "read_when": match.group(3).strip()})
    return reflint.size(json.dumps(entries, ensure_ascii=False, separators=(",", ":")))


def schema_count(root):
    """The commands with a JSON Schema (core/mcp's schemas: COMMANDS of
    schemas.rs and of each family in schemas/)."""
    names = set()
    for name in ["core/mcp/src/schemas.rs"] + lclib.walk(root, "core/mcp/src/schemas", (".rs",)):
        path = os.path.join(root, name)
        if not os.path.isfile(path):
            continue
        text = lclib.read_text(root, name)
        for block in re.findall(r"const COMMANDS: &\[&str\] = &\[(.*?)\];", text, re.S):
            names.update(re.findall(r'"([a-z0-9_.]+)"', block))
    return len(names)


def check_sizes(root, view, features, limit):
    findings = []
    seen = set()
    for heading in view.sections():
        if heading.level == 3:
            bytes_ = reflint.size(view.text(heading))
            if bytes_ > limit:
                seen.add(id(heading))
                findings.append(f"{REFERENCE}{heading.file}:{heading.fline}: ### {heading.title}: {bytes_} bytes, "
                                f"more than model_reference's {limit} (split it into sections of its own)")
    for feature in features:
        heading = view.feature_section(feature)
        if heading is None or id(heading) in seen:
            continue
        bytes_ = reflint.size(view.text(heading))
        if bytes_ > limit:
            seen.add(id(heading))
            findings.append(f"{REFERENCE}{heading.file}:{heading.fline}: the section of the feature type {feature} "
                            f"({heading.title}): {bytes_} bytes, more than model_reference's {limit} "
                            "(move parts into sections of their own)")
    outline = reflint.size(view.outline())
    others = guides_size(root) + schema_count(root) * 24
    cut = max(limit - others, 4096)
    if outline > cut:
        findings.append(f"{REFERENCE}README.md:1: the contents' outline of the level-2 and level-3 headings is "
                        f"{outline} bytes, more than its {cut} (model_reference's {limit} less {others} for the "
                        "guides and the schemas): fewer or shorter headings")
    return findings


# ---------------------------------------------------------------- commands

def owners(root):
    """name -> its owning topic (tools/reference-move/owners.tsv)."""
    out = {}
    path = os.path.join(root, "tools/reference-move/owners.tsv")
    if os.path.isfile(path):
        with open(path, encoding="utf-8") as handle:
            for number, line in enumerate(handle):
                fields = line.rstrip("\n").split("\t")
                if number and len(fields) >= 3:
                    out.setdefault(fields[0], fields[2])
    return out


def check_commands(root, reference, commands, queries, features, limit):
    """reference_tests.rs `every_permitted_command_gets_a_complete_entry`."""
    vocabulary = reflint.Vocabulary([q for q, _ in queries], [c for c, _ in commands], features)
    view = reference.for_agents(vocabulary)
    topics = owners(root)
    findings = []
    for name, line in commands:
        entry = view.item_text("command", name)
        where = f"{apinames.CLASSES}:{line}: command {name}"
        hint = f" (its topic: reference/{topics[name]}.md)" if name in topics else ""
        if entry is None:
            findings.append(f"{where}: the reference names it nowhere{hint}")
            continue
        section, text = entry
        if not section or not text:
            findings.append(f"{where}: only a heading lists it, no section describes it{hint}")
            continue
        if f"| `{name}`" not in text and f"| command `{name}`" not in text:
            if f'"cmd": "{name}"' not in text and f"`{name}`" not in text:
                findings.append(f"{where}: its entry ({section}) neither shows it as \"cmd\": \"{name}\" nor names "
                                f"it in backticks{hint}")
        if reflint.size(text) > limit:
            findings.append(f"{where}: its entry ({section}) is {reflint.size(text)} bytes, cut at {limit}{hint}")
    return findings


def main():
    made = lclib.parser(__doc__.split("\n")[0])
    made.add_argument("--parts", help="the parts to run, comma-separated: " + ", ".join(PARTS))
    args = made.parse_args()
    parts = args.parts.split(",") if args.parts else list(PARTS)
    unknown = [part for part in parts if part not in PARTS]
    if unknown:
        raise lclib.SetupError("unknown part " + ", ".join(unknown) + "; the parts: " + ", ".join(PARTS))
    selection = lclib.Selection(args)
    root = selection.root
    if not os.path.isfile(os.path.join(root, reflint.TOPICS)):
        raise lclib.SetupError(f"no {reflint.TOPICS} in the worktree")
    if selection.mode == "all":
        relevant = True
        link_files = text_files(root)
    else:
        changed = selection.files(lambda name: True)
        relevant = any(RELEVANT.match(name) for name in changed)
        reference_changed = any(name.startswith(REFERENCE) for name in changed)
        link_files = text_files(root) if reference_changed else [
            name for name in changed if name.endswith(TEXT_SUFFIXES)]
    findings = []
    if "links" in parts:
        findings += check_links(root, link_files)
    if relevant and set(parts) & {"sections", "sizes", "commands"}:
        limits = reflint.constants(lclib.read_text(root, "core/mcp/src/reference.rs")) \
            if os.path.isfile(os.path.join(root, "core/mcp/src/reference.rs")) else {}
        limit = limits.get("LIMIT", reflint.LIMIT)
        reflint.ENTRY_WHOLE = limits.get("ENTRY_WHOLE", reflint.ENTRY_WHOLE)
        reference = reflint.Reference.parse(reflint.topic_files(root))
        commands, queries = apinames.external(root)
        features = apinames.feature_types(root)
        if {"sections", "sizes"} & set(parts):
            whole = reference.for_agents(reflint.Vocabulary())
            if "sections" in parts:
                findings += check_sections(root, whole)
            if "sizes" in parts:
                findings += check_sizes(root, whole, features, limit)
        if "commands" in parts:
            findings += check_commands(root, reference, commands, queries, features, limit)
    elif not relevant:
        print(f"{CHECK}: the branch changes nothing the reference's sections, sizes or entries depend on")
    return lclib.report(CHECK, findings, "the API reference as model_reference reads it")


if __name__ == "__main__":
    lclib.run(CHECK, main)
