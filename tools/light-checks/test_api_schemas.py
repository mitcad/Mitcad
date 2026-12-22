#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""api-schemas.py on fixture trees (mitcad#5807): permitted commands
without a JSON Schema, the drift test's WITHOUT_SCHEMA list, spec arms, and
the warning for a command whose fields a branch changed without its
schema (bundle-dev-1156: a field added to set_flat_pattern)."""

import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CLASSES = """// SPDX-License-Identifier: MIT
const COMMANDS: &[(&str, ApiClass)] = &[
    ("foo", Model),
    ("bar", Model),
    ("baz", FileIo),
];

const QUERIES: &[(&str, ApiClass)] = &[
];
"""

SCHEMAS = """// SPDX-License-Identifier: MIT
mod fam;

type Family = (&'static [&'static str], fn(&str) -> Option<Value>);

const FAMILIES: &[Family] = &[
    (fam::COMMANDS, fam::spec),
];

pub(crate) const COMMANDS: &[&str] = &[
    // The first family.
    "foo",
];

fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "foo" => json!({
            "description": "Foo",
            "properties": {
                "body": {"type": "string"},
                "shown": {"type": "boolean"}
            },
            "examples": [{"cmd": "foo", "body": "B"}]
        }),
        _ => return FAMILIES.iter().find_map(|(_, spec)| spec(name)),
    };
    Some(spec)
}
"""

FAMILY = """// SPDX-License-Identifier: MIT
pub(super) const COMMANDS: &[&str] = &["bar"];

pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "bar" => {
            let properties = json!({"a": {"type": "integer"}});
            json!({"properties": properties, "examples": [{"cmd": "bar", "a": 1}]})
        }
        _ => return None,
    };
    Some(spec)
}
"""

TESTS = """// SPDX-License-Identifier: MIT
const WITHOUT_SCHEMA: &[(&str, &str)] = &[];
"""

API = """// SPDX-License-Identifier: MIT
#[derive(Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
pub enum Command {
    Foo {
        body: String,
        #[serde(default)]
        shown: Option<bool>,
    },
    Bar(BarArgs),
    Baz {
        path: String,
    },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BarArgs {
    pub a: i32,
}
"""


def tree(**changes):
    files = {
        "core/model-api/src/classes.rs": CLASSES,
        "core/mcp/src/schemas.rs": SCHEMAS,
        "core/mcp/src/schemas/fam.rs": FAMILY,
        "core/model-tests/api/src/mcp_schema_tests.rs": TESTS,
        "core/model-api/src/lib.rs": API,
        "README.md": "A tree.\n",
    }
    names = {"classes": "core/model-api/src/classes.rs", "schemas": "core/mcp/src/schemas.rs",
             "family": "core/mcp/src/schemas/fam.rs", "tests": "core/model-tests/api/src/mcp_schema_tests.rs",
             "api": "core/model-api/src/lib.rs"}
    for key, text in changes.items():
        files[names[key]] = text
    return files


FACE = API.replace("        shown: Option<bool>,\n", "        shown: Option<bool>,\n        #[serde(default)]\n"
                   "        face: Option<String>,\n")


class ApiSchemas(lctest.Case):
    def run_check(self, *args):
        return self.check("api-schemas.py", *args)

    def test_the_tree_as_it_is_passes(self):
        self.write(tree())
        status, lines = self.run_check("--all")
        self.assertEqual(status, 0, lines)
        self.assertEqual(lines[-1], "api-schemas: ok")

    def test_a_permitted_command_without_a_schema_is_a_finding(self):
        self.write(tree(family=FAMILY.replace('&["bar"]', "&[]")))
        status, lines = self.run_check("--all")
        self.assertEqual(status, 1, lines)
        findings = self.findings(lines)
        # bar (Model) has none; baz (FileIo) needs none.
        self.assertEqual(len(findings), 1, lines)
        self.assertTrue(findings[0].startswith("core/model-api/src/classes.rs:4: command bar: an external command"),
                        lines)

    def test_a_family_module_families_does_not_name_is_no_schema(self):
        self.write(tree(schemas=SCHEMAS.replace("    (fam::COMMANDS, fam::spec),\n", "")))
        status, lines = self.run_check("--all")
        self.assertEqual(status, 1, lines)
        findings = self.findings(lines)
        self.assertEqual(len(findings), 1, lines)
        self.assertIn("command bar: no schema: its name is in COMMANDS of core/mcp/src/schemas/fam.rs", findings[0])
        self.assertIn("append (fam::COMMANDS, fam::spec) at the end of FAMILIES", findings[0])

    def test_the_without_schema_list_as_the_test_reads_it(self):
        listed = TESTS.replace("&[];", '&[\n    ("foo", "a reason"),\n    ("qux", ""),\n    ("qux", "twice"),\n];')
        self.write(tree(tests=listed))
        status, lines = self.run_check("--all")
        self.assertEqual(status, 1, lines)
        text = "\n".join(self.findings(lines))
        self.assertIn("command foo: has a schema (core/mcp/src/schemas.rs) and is listed in WITHOUT_SCHEMA", text)
        self.assertIn("mcp_schema_tests.rs:4: WITHOUT_SCHEMA qux: listed without its reason", text)
        self.assertIn("mcp_schema_tests.rs:5: WITHOUT_SCHEMA qux: listed a second time", text)
        self.assertIn("WITHOUT_SCHEMA qux: not a command MCP permits", text)
        # A listed permitted command without a schema still fails the test.
        self.write(tree(tests=TESTS.replace("&[];", '&[("bar", "a reason")];'),
                        family=FAMILY.replace('&["bar"]', "&[]")))
        status, lines = self.run_check("--all")
        self.assertEqual(status, 1, lines)
        self.assertIn("WITHOUT_SCHEMA of core/model-tests/api/src/mcp_schema_tests.rs lists it", "\n".join(lines))

    def test_a_listed_command_without_its_spec_arm_is_a_finding(self):
        self.write(tree(schemas=SCHEMAS.replace('    "foo",\n', '    "foo",\n    "zed",\n')))
        status, lines = self.run_check("--all")
        self.assertEqual(status, 1, lines)
        self.assertEqual([line.split(": command ")[0] for line in self.findings(lines)],
                         ["core/mcp/src/schemas.rs:13"], lines)
        self.assertIn('command zed: listed with a schema but no spec arm ("zed" =>', lines[0])

    def test_a_field_added_without_its_schema_warns(self):
        # bundle-dev-1156: a field added to a command, its schema's file
        # not changed.
        self.base(tree())
        self.commit({"core/model-api/src/lib.rs": FACE})
        status, lines = self.run_check("--base", "base")
        self.assertEqual(status, 3, lines)
        warnings = self.findings(lines)
        self.assertEqual(len(warnings), 1, lines)
        self.assertTrue(warnings[0].startswith("core/model-api/src/lib.rs:5: warning: command foo: the branch changed "
                                               "its fields (+face) but not its JSON Schema in core/mcp/src/schemas.rs"),
                        lines)
        self.assertEqual(lines[-1], "api-schemas: 1 warning(s), no finding: permitted commands and their JSON Schemas")
        # With the field in its schema's arm: nothing.
        self.commit({"core/mcp/src/schemas.rs": SCHEMAS.replace(
            '"shown": {"type": "boolean"}', '"shown": {"type": "boolean"},\n                "face": {"type": "string"}')})
        status, lines = self.run_check("--base", "base")
        self.assertEqual(status, 0, lines)

    def test_a_changed_schema_file_still_needs_the_field_in_its_arm(self):
        self.base(tree())
        removed = FACE.replace("        #[serde(default)]\n        shown: Option<bool>,\n", "")
        self.commit({"core/model-api/src/lib.rs": removed,
                     "core/mcp/src/schemas.rs": SCHEMAS.replace('"Foo"', '"Foo, changed"')})
        status, lines = self.run_check("--base", "base")
        self.assertEqual(status, 3, lines)
        text = "\n".join(self.findings(lines))
        self.assertIn("command foo: the branch added the field(s) face, which its JSON Schema's arm in "
                      "core/mcp/src/schemas.rs does not name", text)
        self.assertIn("command foo: the branch took away the field(s) shown, which its JSON Schema's arm in "
                      "core/mcp/src/schemas.rs still names", text)

    def test_a_command_s_struct_changed_without_its_schema_warns(self):
        self.base(tree())
        self.commit({"core/model-api/src/lib.rs": API.replace("    pub a: i32,\n", "    pub a: i32,\n    pub b: i32,\n")})
        status, lines = self.run_check("--base", "base")
        self.assertEqual(status, 3, lines)
        self.assertIn("command bar: the branch changed its fields (+b) but not its JSON Schema in "
                      "core/mcp/src/schemas/fam.rs", "\n".join(lines))
        # An arm built from a value (not a literal properties object) is not
        # compared field by field once its file changed.
        self.commit({"core/mcp/src/schemas/fam.rs": FAMILY.replace("integer", "number")})
        status, lines = self.run_check("--base", "base")
        self.assertEqual(status, 0, lines)

    def test_ref_reads_a_branch_without_its_checkout(self):
        self.base(tree())
        self.git("checkout", "-q", "-b", "other")
        self.commit({"core/model-api/src/lib.rs": FACE})
        self.git("checkout", "-q", "work")
        status, lines = self.run_check("--base", "base")
        self.assertEqual(status, 0, lines)
        self.assertEqual(lines[-1], "api-schemas: neither the commands' Rust sources nor their schemas changed")
        status, lines = self.run_check("--base", "base", "--ref", "other")
        self.assertEqual(status, 3, lines)
        self.assertIn("command foo: the branch changed its fields (+face)", "\n".join(lines))
        # A permitted command without a schema on the other branch.
        self.git("checkout", "-q", "other")
        self.commit({"core/mcp/src/schemas/fam.rs": FAMILY.replace('&["bar"]', "&[]")})
        self.git("checkout", "-q", "work")
        status, lines = self.run_check("--base", "base", "--ref", "other")
        self.assertEqual(status, 1, lines)
        self.assertIn("command bar: an external command", "\n".join(lines))

    def test_run_all_shows_a_warning_and_passes(self):
        self.base(tree())
        self.commit({"core/model-api/src/lib.rs": FACE})
        command = [sys.executable, "-I", os.path.join(lctest.HERE, "run-all.py"), self.root, "--base", "base",
                   "--only", "api-schemas,design-rows"]
        result = subprocess.run(command, capture_output=True, text=True)
        self.assertEqual(result.returncode, 0, result.stdout + result.stderr)
        lines = result.stdout.splitlines()
        at = lines.index("WARN  api-schemas (permitted commands' JSON Schemas; fields changed without their schema)")
        self.assertTrue(lines[at + 1].startswith("      core/model-api/src/lib.rs:5: warning: command foo"), lines)
        self.assertTrue(any(line.startswith("      repeat: ") for line in lines[at:]), lines)
        self.assertIn("ok    design-rows (design rows that fail on purpose)", lines)


if __name__ == "__main__":
    lctest.main()
