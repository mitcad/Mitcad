#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""cli-script-keys.py and rustscan.py on fixture sources (mitcad#5410)."""

import json
import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402
import rustscan  # noqa: E402

LIB = r'''
// SPDX-License-Identifier: MIT
use serde::Deserialize;

/// A command: "uid" in a comment // is no field.
named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum Command {
        "add_feature" => AddFeature {
            def: Value,
            #[serde(default)]
            name: Option<String>,
            /// The uid, as a script gives it.
            #[serde(default)]
            uid: Option<String>,
            #[serde(default, rename = "type")]
            kind: Option<HashMap<String, Vec<(f64, f64)>>>,
            #[serde(default, alias = "old_name")]
            r#new_name: Option<String>,
            #[serde(skip)]
            hidden: bool,
        },
        "set_thing" => SetThing(Box<Thing>),
        "loose" => Loose(Box<LooseThing>),
        "nothing" => Nothing,
    }
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
enum PreviewCommand {
    AddFeature {
        def: Value,
        #[serde(default)]
        name: Option<String>,
    },
}

#[derive(Debug, Deserialize)]
#[serde(tag = "cmd", rename_all = "snake_case")]
enum OpenCommand {
    OpenOne { value: f64 },
    #[serde(rename = "flat.one")]
    Flat {
        #[serde(flatten)]
        rest: Value,
    },
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct Thing {
    pub(crate) value: f64,
    #[serde(default)]
    pub text: String,
}

#[derive(Debug, Deserialize)]
pub(crate) struct LooseThing {
    value: f64,
}

const NOT_A_COMMAND: &str = "#[serde(tag = \"cmd\")] enum Fake { X { y: f64 } }";
const QUOTE: char = '"';
fn life<'a>(x: &'a str) -> &'a str { x }
'''

SCRIPT = [
    {"comment": "SPDX-License-Identifier: MIT"},
    {"cmd": "add_feature", "uid": "F1", "def": {}, "type": "x", "old_name": "n"},
    {"cmd": "add_feature", "def": {}, "colour": "red"},
    {"preview": {"cmd": "add_feature", "uid": "F2", "def": {}}},
    {"preview": {"cmd": "add_feature", "def": {}}, "error_contains": "no"},
    {"cmd": "set_thing", "value": 1, "text": "a", "extra": 2},
    {"cmd": "loose", "value": 1, "anything": 2},
    {"cmd": "open_one", "value": 1, "anything": 2},
    {"cmd": "flat.one", "anything": 2},
    {"cmd": "nothing", "hidden": True},
    {"cmd": "unknown_command", "x": 1},
    {"expect": {"command": {"cmd": "add_feature", "bad": 1}, "error_contains": "unknown field"}},
]


class CliScriptKeys(lctest.Case):
    def fixture(self):
        text = "[\n" + ",\n".join("  " + json.dumps(step) for step in SCRIPT) + "\n]\n"
        self.write({"core/model-api/src/lib.rs": LIB, "tools/cli/tests/script.json": text})

    def test_the_variants_and_their_fields(self):
        self.fixture()
        every, preview = rustscan.commands(self.root)
        self.assertEqual(sorted(every), ["add_feature", "flat.one", "loose", "nothing", "open_one", "set_thing"])
        add = every["add_feature"][0]
        self.assertFalse(add.open)
        self.assertEqual(add.keys, {"def", "name", "uid", "type", "new_name", "old_name"})
        self.assertEqual(every["set_thing"][0].keys, {"value", "text"})
        self.assertFalse(every["set_thing"][0].open)
        self.assertTrue(every["loose"][0].open)
        self.assertTrue(every["open_one"][0].open)
        self.assertTrue(every["flat.one"][0].open)
        self.assertEqual(every["nothing"][0].keys, set())
        self.assertEqual(sorted(preview), ["add_feature"])
        self.assertEqual(preview["add_feature"][0].keys, {"def", "name"})

    def test_unknown_keys_are_named_with_their_step(self):
        self.fixture()
        status, lines = self.check("cli-script-keys.py", "--all")
        self.assertEqual(status, 1, lines)
        found = self.findings(lines)
        self.assertEqual(len(found), 4, lines)
        self.assertTrue(found[0].startswith("tools/cli/tests/script.json:4: steps[2]: the command add_feature "
                                            "takes no `colour`"), found[0])
        self.assertTrue(found[1].startswith("tools/cli/tests/script.json:5: steps[3]: the preview of add_feature "
                                            "takes no `uid`"), found[1])
        self.assertIn("steps[5]: the command set_thing takes no `extra`", found[2])
        self.assertIn("steps[9]: the command nothing takes no `hidden`", found[3])

    def test_only_changed_scripts_are_read(self):
        self.base({"core/model-api/src/lib.rs": LIB,
                   "tools/cli/tests/old.json": json.dumps([{"cmd": "add_feature", "def": {}, "bad": 1}])})
        status, lines = self.check("cli-script-keys.py", "--base", "base")
        self.assertEqual(status, 0, lines)
        self.write({"tools/cli/tests/new.json": json.dumps([{"preview": {"cmd": "add_feature", "uid": "F1",
                                                                         "def": {}}}])})
        status, lines = self.check("cli-script-keys.py", "--base", "base")
        self.assertEqual(status, 1, lines)
        self.assertEqual([line.split(":")[0] for line in self.findings(lines)], ["tools/cli/tests/new.json"])
        # A changed command enum: every script again, a UI test's setup too.
        self.write({"core/model-api/src/lib.rs": LIB + "// changed\n",
                    "tools/ui-scripts/setup.json": json.dumps([{"cmd": "set_thing", "value": 1, "wrong": 2}])})
        self.git("add", "tools/ui-scripts/setup.json")
        status, lines = self.check("cli-script-keys.py", "--base", "base")
        self.assertEqual(status, 1, lines)
        self.assertEqual([line.split(":")[0] for line in self.findings(lines)],
                         ["tools/cli/tests/new.json", "tools/cli/tests/old.json", "tools/ui-scripts/setup.json"])

    def test_the_tokenizer_skips_strings_comments_and_lifetimes(self):
        toks = rustscan.tokens('let s = "a // b"; // zz\n let r = r#"x " y"#; let c = \'"\'; '
                               'fn f<\'a>() {} /* yy /* nested */ ww */ done')
        self.assertIn(("str", "a // b"), toks)
        self.assertIn(("str", 'x " y'), toks)
        self.assertIn(("char", '"'), toks)
        for word in ("zz", "yy", "ww", "a"):
            self.assertNotIn(("id", word), toks)
        self.assertEqual(toks[-1], ("id", "done"))


if __name__ == "__main__":
    lctest.main()
