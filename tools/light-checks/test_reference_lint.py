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

Short text.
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
}


class ReferenceLint(lctest.Case):
    def test_a_clean_reference_has_no_finding(self):
        self.write(FILES)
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
        self.write(broken)
        status, lines = self.check("reference-lint.py", "--all")
        self.assertEqual(status, 1, lines)
        found = self.findings(lines)
        expected = [
            ("core/mcp/src/schemas/doc.rs:2:", 'section "Missing section": no heading'),
            ("core/model-api/src/reference/core.md:13:", "solids.md#nothing-here: no heading of that file"),
            ("docs/b.md:1:", "commands.md#undo: a link into the old reference stub"),
            ("docs/b.md:1:", "core.md#gone: no heading of that file"),
            ("core/model-api/src/reference/solids.md:5:", "### extrude: "),
            ("core/model-api/src/classes.rs:4:", "command tight_one: its entry (Tight examples) neither shows"),
            ("core/model-api/src/classes.rs:5:", "command absent_one: the reference names it nowhere"),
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
        self.assertEqual(view.outline(), "Commands\nPresent section\nFeature definitions\n  extrude\n")


if __name__ == "__main__":
    lctest.main()
