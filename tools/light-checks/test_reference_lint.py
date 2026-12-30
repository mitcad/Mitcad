#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""reference-lint.py, reflint.py and query-purposes.py on a fixture
reference (mitcad#5410)."""

import os
import sys

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
sys.path.insert(1, os.path.join(os.path.dirname(HERE), "reference-move"))

import lctest  # noqa: E402
import reflib  # noqa: E402
import reflint  # noqa: E402

FENCE = "`" * 3

CORE = f"""# Core

## Commands

| Command | Fields | Result |
|---|---|---|
| `undo` | none | ok |
| `tight_one` | x | ok |

## Present section (mitcad#12)

Text. See [solids](solids.md#extrude) and [own](#commands).
"""

SOLIDS = f"""# Solids

## Feature definitions

### extrude

{FENCE}json
{{"cmd": "add_feature", "def": {{"type": "extrude"}}}}
{FENCE}

Short text. Its bodies: `{{"query": "bodies"}}`.
"""

MANIFEST = """source\toccurrence\tlevel\ttopic\tby\theading
commands.md\t1\t2\tcore\tscript\tCommands
commands.md\t1\t2\tcore\tscript\tPresent section (mitcad#12)
commands.md\t1\t2\tsolids\tscript\tFeature definitions
commands.md\t1\t3\tsolids\tscript\textrude
"""

EXAMPLES = """// SPDX-License-Identifier: MIT
pub const QUERY_EXAMPLES: &[(&str, &str)] = &[
    (
        "mount_preview",
        r#"{"query": "mount_preview", "at": [0, 0, 0]}"#,
    ),
];
"""

CLASSES = """// SPDX-License-Identifier: MIT
const COMMANDS: &[(&str, ApiClass)] = &[
    ("undo", Model),
    ("tight_one", Model),
    ("export", FileIo),
];

const QUERIES: &[(&str, ApiClass)] = &[
    ("bodies", Model),
    ("dxf_info", FileIo),
    ("mount_preview", Internal),
];

const MODEL_FORMS: &[&str] = &[
];

const QUERY_MODEL_FORMS: &[&str] = &["mount_preview"];
"""

PURPOSES = """// SPDX-License-Identifier: MIT
pub const QUERY_PURPOSES: &[(&str, &str)] = &[
    (
        "bodies",
        "Lists the bodies.",
    ),
    ("mount_preview", "Previews a mount."),
];
"""

FILES = {
    "tools/reference-move/topics.tsv": "topic\ttitle\tholds\ncore\tCore\tthe core\nsolids\tSolids\tsolids\n",
    "core/model-api/src/reference/core.md": CORE,
    "core/model-api/src/reference/solids.md": SOLIDS,
    "core/model-api/src/commands.md": "# MitCad document API\n\nSee reference/README.md.\n",
    "core/model-api/src/classes.rs": CLASSES,
    "core/model/src/features/extrude.rs": 'pub const TYPE: &\'static str = "extrude";\n',
    "core/mcp/src/reference.rs": "pub const LIMIT: usize = 2 * 1024;\nconst ENTRY_WHOLE: usize = 16 * 1024;\n",
    "core/mcp/src/schemas/doc.rs": 'const D: &str = "model_reference {\\"section\\": \\"Present section\\"}";\n',
    "core/mcp/src/query_purposes.rs": PURPOSES,
    "docs/a.md": "See [the section](../core/model-api/src/reference/core.md#present-section-mitcad12).\n",
    "tools/reference-move/manifest.tsv": MANIFEST,
    "core/mcp/src/query_examples.rs": EXAMPLES,
}


CORE_FILE = "core/model-api/src/reference/core.md"
SOLIDS_FILE = "core/model-api/src/reference/solids.md"
CLASSES_FILE = "core/model-api/src/classes.rs"
EXAMPLES_FILE = "core/mcp/src/query_examples.rs"
MANIFEST_FILE = "tools/reference-move/manifest.tsv"
# To the root from a folder two deep; in a link put in at run time, as this
# file's own links are read too.
UP = "../../"


def line_of(text, part):
    """The line (from 1) of a text where a part first appears."""
    return text[:text.index(part)].count("\n") + 1


def at(name, text, part):
    """A finding's place, `<file>:<line>:`, of the line where a part of the
    file's text first appears."""
    return f"{name}:{line_of(text, part)}:"


class ReferenceLint(lctest.Case):
    def test_a_clean_reference_has_no_finding(self):
        # Also with more headings than one answer of model_reference holds:
        # none has to be shorter for room (mitcad#7889).
        headings = "".join(f"\n## Section {n} with a heading for its reader\n\nText.\n" for n in range(200))
        self.write({**FILES, CORE_FILE: CORE + headings})
        status, lines = self.check("reference-lint.py", "--all")
        self.assertEqual(status, 0, lines)

    def test_every_part_finds_its_slip(self):
        broken = dict(FILES)
        broken["core/model-api/src/reference/core.md"] = CORE.replace("| `tight_one` | x | ok |\n", "") + (
            "\nAlso [gone](solids.md#nothing-here).\n\n## Tight examples\n\n"
            f"{FENCE}json\n{{\"cmd\":\"tight_one\",\"x\":1}}\n{FENCE}\n")
        broken["core/model-api/src/reference/solids.md"] = SOLIDS + ("Long text of the definition. " * 100) + "\n"
        broken["core/model-api/src/classes.rs"] = CLASSES.replace('("export", FileIo)',
                                                                  '("absent_one", Model),\n    ("export", FileIo)')
        broken["core/mcp/src/schemas/doc.rs"] += 'const E: &str = r#"{"section": "Missing section"}"#;\n'
        broken["docs/b.md"] = ("[old](../core/model-api/src/commands.md#undo) and "
                               "[gone](../core/model-api/src/reference/core.md#gone)\n")
        broken["app/command-notes/solids-panel.md"] = (
            f"# Solids panel\n\n[extrude]({UP}{SOLIDS_FILE}#extrude) and [its end]({UP}{SOLIDS_FILE}#extrude-end)\n")
        broken[MANIFEST_FILE] = MANIFEST + "commands.md\t1\t2\tsolids\tscript\tTight examples\n"
        self.write(broken)
        status, lines = self.check("reference-lint.py", "--all")
        self.assertEqual(status, 1, lines)
        found = self.findings(lines)
        expected = [
            ("core/mcp/src/schemas/doc.rs:2:", 'section "Missing section": no heading'),
            ("core/model-api/src/reference/core.md:13:", "solids.md#nothing-here: no heading of that file"),
            ("docs/b.md:1:", "commands.md#undo: a link into the old reference stub"),
            ("docs/b.md:1:", "core.md#gone: no heading of that file"),
            ("app/command-notes/solids-panel.md:3:", "solids.md#extrude-end: no heading of that file"),
            ("core/model-api/src/reference/solids.md:5:", "### extrude: "),
            ("core/model-api/src/classes.rs:4:", "command tight_one: its entry (Tight examples) neither shows"),
            ("core/model-api/src/classes.rs:5:", "command absent_one: the reference names it nowhere"),
            (f"core/model-api/src/reference/core.md:{line_of(broken[CORE_FILE], '## Tight')}:",
             "## Tight examples: tools/reference-move/manifest.tsv has it in the topic solids, not in core"),
        ]
        for prefix, text in expected:
            self.assertTrue(any(line.startswith(prefix) and text in line for line in found),
                            f"{prefix} {text} not in:\n" + "\n".join(found))
        self.assertEqual(len(found), len(expected), "\n".join(found))

    def test_a_branch_reads_the_links_of_every_file_once_a_heading_changes(self):
        self.base(FILES)
        status, lines = self.check("reference-lint.py", "--base", "base")
        self.assertEqual(status, 0, lines)
        self.write({"docs/c.md": "[x](../core/model-api/src/reference/solids.md#extrude-mitcad1)\n"})
        status, lines = self.check("reference-lint.py", "--base", "base")
        self.assertEqual(status, 1, lines)
        self.assertEqual([line.split(":")[0] for line in self.findings(lines)], ["docs/c.md"])
        self.assertIn("reference-lint: the branch changes nothing the reference's sections, sizes or entries "
                      "depend on", lines)
        self.write({"docs/c.md": "nothing\n",
                    "core/model-api/src/reference/core.md": CORE.replace("(mitcad#12)", "(mitcad#13)")})
        status, lines = self.check("reference-lint.py", "--base", "base")
        self.assertEqual(status, 1, lines)
        self.assertEqual([line.split(":")[0] for line in self.findings(lines)], ["docs/a.md"])

    def test_the_manifest_part_compares_a_heading_with_its_row(self):
        files = dict(FILES)
        files[CORE_FILE] = CORE + (
            "\n### Deeper detail\n\nText.\n\n## Unlisted heading\n\nText.\n\n"
            f"{FENCE}markdown\n## Not a heading in a code block\n{FENCE}\n\n#### Deepest\n\nText.\n")
        files[SOLIDS_FILE] = SOLIDS + (
            "\n## Commands\n\n### Solid commands\n\nText.\n\n"
            "## Present section (mitcad#12)\n\nIts own text here.\n")
        files[MANIFEST_FILE] = MANIFEST + ("commands.md\t1\t2\tsolids\tscript\tDeeper detail\n"
                                           "commands.md\t1\t3\tsolids\tscript\tSolid commands\n"
                                           "commands.md\t1\t4\tcore\tscript\tDeepest\n")
        self.write(files)
        status, lines = self.check("reference-lint.py", "--all", "--parts", "manifest")
        self.assertEqual(status, 1, lines)
        solids = files[SOLIDS_FILE]
        # A heading without a row (## Unlisted heading, and ### Deeper
        # detail, whose row is of another level), a heading in a code
        # block, a context heading of another topic (## Commands before its
        # ### Solid commands) and the files' titles have no finding.
        self.assertEqual(self.findings(lines), [
            f"{SOLIDS_FILE}:{line_of(solids, '## Present')}: ## Present section (mitcad#12): {MANIFEST_FILE} "
            "has it in the topic core, not in solids (move the section to that topic's file; a new section gets a "
            "heading of its own)",
        ], lines)

    def test_the_examples_part_finds_a_query_without_an_example(self):
        files = dict(FILES)
        files[CLASSES_FILE] = CLASSES.replace(
            '    ("mount_preview", Internal),\n',
            '    ("mount_preview", Internal),\n'
            '    ("block_query", Model),\n    ("array_query", Model),\n    ("line_query", Model),\n'
            '    ("tight_query", Model),\n    ("bare_query", Model),\n    ("fielded_query", Model),\n'
            '    ("text_query", Model),\n    ("hidden_query", Model),\n    ("internal_query", Internal),\n')
        files[CORE_FILE] = CORE + (
            "\n## Queries\n\n| Query | Fields | Result |\n|---|---|---|\n"
            "| `bare_query` |  | a list |\n| `fielded_query` | `x` | a value |\n\n"
            f"{FENCE}json\n{{\"query\": \"block_query\", \"x\": 1}}\n{FENCE}\n\n"
            f"{FENCE}json\n[{{\"query\": \"bodies\"}}, {{\"query\": \"array_query\"}}]\n{FENCE}\n\n"
            f"{FENCE}\n// one request a line\n{{\"query\": \"line_query\", \"x\": 2}},\n{FENCE}\n\n"
            "Asked as `{\"query\":\"tight_query\",\"a\":1}`.\n\n"
            f"{FENCE}text\nRun {{\"query\": \"text_query\", x}} for it\n{FENCE}\n\n"
            "## Internal notes\n\n<!-- mcp: internal -->\n\n"
            f"{FENCE}json\n{{\"query\": \"hidden_query\"}}\n{FENCE}\n")
        files[EXAMPLES_FILE] = EXAMPLES.replace("];", (
            '    ("mount_preview", r#"{"query": "mount_preview"}"#),\n'
            '    ("dxf_info", r#"{"query": "dxf_info"}"#),\n'
            '    ("bodies", r#"{"query": "datums"}"#),\n'
            '    ("line_query", r#"not json"#),\n];'))
        self.write(files)
        status, lines = self.check("reference-lint.py", "--all", "--parts", "examples")
        self.assertEqual(status, 1, lines)
        classes, examples = files[CLASSES_FILE], files[EXAMPLES_FILE]
        # An example in a code block, in an array, on a line of a block,
        # in inline code, and a row without fields are enough; a block
        # that is no JSON and a section cut for agents are not.
        expected = [
            (at(CLASSES_FILE, classes, '("fielded_query"'), "query fielded_query: no example"),
            (at(CLASSES_FILE, classes, '("text_query"'), "query text_query: no example"),
            (at(CLASSES_FILE, classes, '("hidden_query"'), "query hidden_query: no example"),
            (at(EXAMPLES_FILE, examples, '("mount_preview", r#'), "query mount_preview: its example a second time"),
            (at(EXAMPLES_FILE, examples, '("dxf_info"'),
             "query dxf_info: an example of a name that is no external query"),
            (at(EXAMPLES_FILE, examples, '("bodies"'), "query bodies: its example asks another query ('datums')"),
            (at(EXAMPLES_FILE, examples, '("line_query"'), "query line_query: its example is no JSON object"),
        ]
        found = self.findings(lines)
        self.assertEqual(len(found), len(expected), lines)
        for line, (prefix, text) in zip(found, expected):
            self.assertTrue(line.startswith(prefix + " ") and text in line, f"{prefix} {text}: {line}")

    def test_a_branch_with_a_new_query_or_heading_is_checked(self):
        self.base(FILES)
        status, lines = self.check("reference-lint.py", "--base", "base", "--parts", "manifest,examples")
        self.assertEqual(status, 0, lines)
        classes = CLASSES.replace('("bodies", Model),', '("bodies", Model),\n    ("fresh_query", Model),')
        core = CORE + "\n## A new section\n\nText.\n\n### extrude\n\nText.\n"
        self.commit({CLASSES_FILE: classes, CORE_FILE: core})
        status, lines = self.check("reference-lint.py", "--base", "base", "--parts", "manifest,examples")
        self.assertEqual(status, 1, lines)
        self.assertEqual([" ".join(line.split(" ")[:4]) for line in self.findings(lines)], [
            at(CORE_FILE, core, "### extrude") + f" ### extrude: {MANIFEST_FILE}",
            at(CLASSES_FILE, classes, '("fresh_query"') + " query fresh_query: no"], lines)

    def test_query_purposes(self):
        self.write(FILES)
        status, lines = self.check("query-purposes.py", "--all")
        self.assertEqual(status, 0, lines)
        self.write({"core/model-api/src/classes.rs": CLASSES.replace('("dxf_info", FileIo)',
                                                                     '("dxf_info", FileIo),\n    ("new_query", Model)'),
                    "core/mcp/src/query_purposes.rs": PURPOSES.replace(
                        '    ("mount_preview", "Previews a mount."),\n',
                        '    ("mount_preview", "Previews a mount."),\n    ("dxf_info", "Reads a file."),\n'
                        '    ("bodies", "Again."),\n')})
        status, lines = self.check("query-purposes.py", "--all")
        self.assertEqual(status, 1, lines)
        self.assertEqual([" ".join(line.split(" ")[:3]) for line in self.findings(lines)], [
            "core/model-api/src/classes.rs:11: query new_query:",
            "core/mcp/src/query_purposes.rs:8: query dxf_info:",
            "core/mcp/src/query_purposes.rs:9: query bodies:"], lines)

    def test_the_ported_heading_rules(self):
        self.assertEqual(reflint.shown_title("Walls (#12, mitcad#14) that meet"), "Walls that meet")
        self.assertEqual(reflint.shown_title("Frames of members (mitcad#485)"), "Frames of members")
        self.assertEqual(reflint.shown_title("Spacing (in mm)"), "Spacing (in mm)")
        self.assertEqual(reflint.shown_title("(mitcad#5)"), "(mitcad#5)")
        self.assertEqual(reflint.listed("Face features: shell, draft"), ["shell", "draft"])
        self.assertEqual(reflint.listed("rib and web"), ["rib", "web"])
        self.assertEqual(reflib.slug("A `b` c (mitcad#1)"), "a-b-c-mitcad1")
        self.assertEqual(reflib.anchors(["X", "X", "Y"]), ["x", "x-1", "y"])
        reference = reflint.Reference.parse([("core.md", CORE), ("solids.md", SOLIDS)])
        # The whole reference finds it by its words; agents see it without
        # its issue number, by its name.
        self.assertEqual([h.title for h in reference.find_sections("present section")],
                         ["Present section (mitcad#12)"])
        view = reference.for_agents(reflint.Vocabulary())
        self.assertEqual([h.title for h in view.find_sections("present section")], ["Present section"])
        self.assertEqual(view.feature_section("extrude").title, "extrude")


if __name__ == "__main__":
    lctest.main()
