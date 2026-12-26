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
  in a section that did not otherwise name the command);
- manifest: a heading of levels 2 to 6 of the topic files, outside code
  blocks, that has a row (heading, level) in
  tools/reference-move/manifest.tsv is in that row's topic unless it is a
  context heading (one whose next line is a heading a level deeper), as
  core/mcp's `every_heading_with_a_row_is_in_its_topic` reads them. The
  rows are those of the old files: a heading without one is new, and no
  fault (mitcad#6632);
- examples: every query an external client may run has an example on
  its page of the generated API reference, by core/mcp's
  `no_name_is_without_an_example` rule (api_reference.rs `item_page`):
  a code block or inline code of the reference as agents see it whose
  JSON is `{"query": "<name>", ...}`, else its entry in QUERY_EXAMPLES
  (core/mcp/src/query_examples.rs), else a table row whose Fields cell is
  empty; and every QUERY_EXAMPLES entry is a request of its own external
  query, listed once (query_examples.rs's own test; bundle-dev-1148 and
  five bundles before it: a new query without an example). A fields cell
  counts as empty only when it is blank (the generator's cleaning of
  ticket references is not ported), and an example that names a ticket
  is left to reference-tickets.py.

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
import kept  # noqa: E402
import lclib  # noqa: E402
import reflib  # noqa: E402  (its heading and anchor code)
import reflint  # noqa: E402

CHECK = "reference-lint"
PARTS = ("sections", "links", "sizes", "commands", "manifest", "examples")
# The parts that read the reference as a whole, when the branch changed
# what they depend on.
WHOLE_PARTS = {"sections", "sizes", "commands", "manifest", "examples"}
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


def with_links(root, names):
    """The files that may link into the reference: those of the reference,
    and those with a link and the word `reference/` or an old file's name.
    What a run read of a text the next one takes by git's name of it."""
    if len(names) < 100:
        return names
    known, texts = kept.blobs(root), kept.Kept("links", [os.path.abspath(__file__)])

    def links(name):
        try:
            text = lclib.read_text(root, name)
        except OSError:
            return True                 # for check_links to pass over
        return "](" in text and any(word in text for word in ("reference/",) + OLD_FILES)

    out = [name for name in names if os.path.dirname(name) + "/" == REFERENCE
           or (texts.of(known[name], lambda: links(name)) if name in known else links(name))]
    texts.save()
    return out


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


# ---------------------------------------------------------------- manifest

MANIFEST = "tools/reference-move/manifest.tsv"


def manifest_rows(root):
    """reference_files_tests.rs `manifest`: (heading, level) -> the topics
    whose rows have it."""
    path = os.path.join(root, MANIFEST)
    if not os.path.isfile(path):
        raise lclib.SetupError(f"no {MANIFEST} in the worktree")
    rows = {}
    with open(path, encoding="utf-8") as handle:
        lines = reflint.rust_lines(handle.read())
    for line in lines[1:]:
        fields = line.split("\t")
        if len(fields) != 6:
            continue
        level = int(fields[2]) if fields[2].isascii() and fields[2].isdigit() else 0
        rows.setdefault((fields[5], level), set()).add(fields[3])
    return rows


def check_manifest(root, files):
    """reference_files_tests.rs `headings_of_other_topics`: files are the
    topic files (name, text)."""
    rows = manifest_rows(root)
    findings = []
    for file, text in files:
        topic = file[:-len(".md")] if file.endswith(".md") else file
        lines = reflint.rust_lines(text)
        fenced = False
        for i, line in enumerate(lines):
            if line.lstrip().startswith("```"):
                fenced = not fenced
                continue
            level = len(line) - len(line.lstrip("#"))
            # The topic files' own titles (level 1) are not the old files'.
            if fenced or not 2 <= level <= 6 or not line[level:].startswith(" "):
                continue
            title = line[level:].strip()
            where = f"{REFERENCE}{file}:{i + 1}: {'#' * level} {title}"
            topics = rows.get((title, level))
            if topics is None:
                continue
            # A context heading: another topic's section heading before a
            # subsection of it, with no text of its own.
            following = next((rest for rest in lines[i + 1:] if rest.strip()), None)
            context = following is not None and following.startswith("#" * (level + 1) + " ")
            if topic not in topics and not context:
                findings.append(f"{where}: {MANIFEST} has it in the topic {', '.join(sorted(topics))}, not in "
                                f"{topic} (move the section to that topic's file; a new section gets a heading "
                                "of its own)")
    return findings


# ---------------------------------------------------------------- examples

QUERY_EXAMPLES = "core/mcp/src/query_examples.rs"
# The headless server's two print imports, which api_reference_tests.rs
# `permitted` adds to the commands of classes.rs.
PRINT_IMPORTS = ("import_print_profile", "import_slicer_presets")
QUERY_KEY = re.compile(r'"query": ?"([^"]*)"')
INLINE_QUERY = re.compile(r'\{"query": ?"([^"]*)"')


def query_examples(root):
    """QUERY_EXAMPLES of query_examples.rs: [(name, its JSON text or None,
    line)] in order."""
    path = os.path.join(root, QUERY_EXAMPLES)
    if not os.path.isfile(path):
        return []
    text = lclib.read_text(root, QUERY_EXAMPLES)
    start = text.find("const QUERY_EXAMPLES")
    if start < 0:
        return []
    end = text.find("\n];", start)
    end = end if end >= 0 else len(text)
    out = []
    entry = re.compile(r'\(\s*"([a-z0-9_.]+)"\s*,\s*(?:r#"(.*?)"#)?', re.S)
    for match in entry.finditer(text, start, end):
        out.append((match.group(1), match.group(2), line_at(text, match.start())))
    return out


def json_value(text):
    try:
        return json.loads(text.strip())
    except ValueError:
        return None


def names_query(value, name):
    """api_reference.rs `json_examples`' `names`: an object asking the
    query, or an array with one."""
    if isinstance(value, dict):
        return value.get("query") == name
    if isinstance(value, list):
        return any(isinstance(entry, dict) and entry.get("query") == name for entry in value)
    return False


def has_json_example(found, name):
    """api_reference.rs `json_examples` is not empty: a text whose JSON
    names the query, else a line of it that does."""
    for text in found:
        value = json_value(text)
        if value is not None:
            if names_query(value, name):
                return True
            continue
        for line in text.split("\n"):
            value = json_value(line.strip().rstrip(","))
            if value is not None and names_query(value, name):
                return True
    return False


def found_examples(view):
    """reference.rs `item_examples` for every query at once: name -> the
    code blocks (without their fences) and the inline code that starts as
    its object, in the reference's order."""
    out = {}
    for block in view.blocks:
        lines = view.lines[block.start:block.end]
        if block.kind == reflint.CODE:
            names = set()
            for line in lines:
                names.update(QUERY_KEY.findall(line))
            if names:
                inner = "\n".join(line for line in lines if not line.lstrip().startswith("```"))
                for name in names:
                    out.setdefault(name, []).append(inner)
            continue
        joined = " ".join(line.strip() for line in lines)
        for i, span in enumerate(joined.split("`")):
            match = INLINE_QUERY.match(span) if i % 2 == 1 else None
            if match:
                out.setdefault(match.group(1), []).append(span)
    return out


def cells(line):
    """api_reference/markdown.rs `cells`: split at `|` that is not
    escaped, `\\|` read as `|`."""
    line = line.strip()
    line = line[1:] if line.startswith("|") else line
    line = line[:-1] if line.endswith("|") else line
    out = []
    cell = ""
    i = 0
    while i < len(line):
        c = line[i]
        if c == "\\" and line[i + 1:i + 2] == "|":
            cell += "|"
            i += 2
            continue
        if c == "|":
            out.append(cell.strip())
            cell = ""
        else:
            cell += c
        i += 1
    out.append(cell.strip())
    return out


def fields_cell(view, name):
    """api_reference.rs `item_page`'s `fields_cell`: the first table row of
    the query whose header has a column of its fields; None without one."""
    for header, rows in view.row_lines("query", name):
        head = cells(view.lines[header])
        for row in rows:
            for title, cell in list(zip(head, cells(view.lines[row])))[1:]:
                if "field" in title.lower():
                    return cell
    return None


def check_examples(root, reference, commands, queries, features):
    """api_reference_tests.rs `no_name_is_without_an_example` for the
    queries, and query_examples.rs
    `every_example_is_a_request_of_its_own_external_query`."""
    vocabulary = reflint.Vocabulary([q for q, _ in queries], [c for c, _ in commands] + list(PRINT_IMPORTS),
                                    features)
    view = reference.for_agents(vocabulary)
    found = found_examples(view)
    listed = query_examples(root)
    catalog = {name for name, _, _ in listed}
    findings = []
    for name, line in queries:
        if has_json_example(found.get(name, []), name) or name in catalog:
            continue
        cell = fields_cell(view, name)
        if cell is not None and not cell.strip():
            continue
        findings.append(f"{apinames.CLASSES}:{line}: query {name}: no example on its page of the API reference "
                        f"(show it in its topic file as JSON, `{{\"query\": \"{name}\", ...}}` in a code block "
                        f"or inline code, or append its request at the end of QUERY_EXAMPLES in {QUERY_EXAMPLES})")
    external = {name for name, _ in queries}
    seen = set()
    for name, example, line in listed:
        where = f"{QUERY_EXAMPLES}:{line}: query {name}"
        if name in seen:
            findings.append(f"{where}: its example a second time")
        seen.add(name)
        if name not in external:
            findings.append(f"{where}: an example of a name that is no external query (of class Model in "
                            f"{apinames.CLASSES})")
        if example is None:
            continue
        value = json_value(example)
        if not isinstance(value, dict):
            findings.append(f"{where}: its example is no JSON object")
        elif value.get("query") != name:
            findings.append(f"{where}: its example asks another query ({value.get('query')!r})")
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
        findings += check_links(root, with_links(root, link_files))
    if relevant and set(parts) & WHOLE_PARTS:
        limits = reflint.constants(lclib.read_text(root, "core/mcp/src/reference.rs")) \
            if os.path.isfile(os.path.join(root, "core/mcp/src/reference.rs")) else {}
        limit = limits.get("LIMIT", reflint.LIMIT)
        reflint.ENTRY_WHOLE = limits.get("ENTRY_WHOLE", reflint.ENTRY_WHOLE)
        files = reflint.topic_files(root)
        reference = reflint.Reference.parse(files)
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
        if "manifest" in parts:
            findings += check_manifest(root, files)
        if "examples" in parts:
            findings += check_examples(root, reference, commands, queries, features)
    elif not relevant:
        print(f"{CHECK}: the branch changes nothing the reference's sections, sizes or entries depend on")
    return lclib.report(CHECK, findings, "the API reference as model_reference reads it")


if __name__ == "__main__":
    lclib.run(CHECK, main)
