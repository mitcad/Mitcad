#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""unnamed-modules.py on fixture crates and on this repository's own (mitcad#6796)."""

import os
import re
import sys
import unittest
from unittest import mock

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "unnamed-modules.py"
PART = "core/part/"
LIB = PART + "src/lib.rs"
TREE = {
    "core/Cargo.toml": '[workspace]\nmembers = ["part", "other"]\n',
    PART + "Cargo.toml": '[package]\nname = "x-part"\n',
    LIB: "mod named;\n",
    PART + "src/named.rs": "fn a() {}\n",
    "core/other/Cargo.toml": '[package]\nname = "x-other"\n',
    "core/other/src/lib.rs": "mod named;\n",
    "core/other/src/named.rs": "fn b() {}\n",
}
TEST = "#[test]\nfn runs() {}\n"


class UnnamedModules(lctest.Case):
    def unnamed(self, *args, root=None):
        """The files the check finds."""
        status, lines = self.check(CHECK, *args, root=root)
        found = [re.match(r"([^:]+):1: no module of its crate names this file", line)
                 for line in self.findings(lines)]
        self.assertNotIn(None, found, lines)
        self.assertEqual(status, 1 if found else 0, lines)
        return [match.group(1) for match in found]

    def in_part(self, files):
        """The files of the crate `part` found with these in its src/."""
        self.base({**TREE, **{PART + "src/" + name: text for name, text in files.items()}})
        return [name.removeprefix(PART + "src/") for name in self.unnamed("--all")]

    def test_a_file_without_its_mod_line(self):
        self.assertEqual(self.in_part({"tests_3554.rs": TEST}), ["tests_3554.rs"])

    def test_a_file_named_through_path(self):
        self.assertEqual(self.in_part({
            "lib.rs": '#[cfg(test)]\n#[path = "checks/part_tests.rs"]\nmod tests;\nmod named;\n',
            "checks/part_tests.rs": "mod beside;\n",
            # A file named by #[path] looks for its modules beside itself.
            "checks/beside.rs": TEST,
            # From a file that is no root, #[path] starts at its folder too.
            "named.rs": '#[path = "named_tests.rs"]\nmod tests;\n',
            "named_tests.rs": TEST,
        }), [])

    def test_modules_below_modules(self):
        self.assertEqual(self.in_part({
            "lib.rs": "pub mod named;\npub(crate) mod folder;\nmod r#type;\n#[cfg(windows)]\nmod system;\n"
                      "mod outer {\n    fn f() { if true {} }\n    pub(super) mod inner;\n"
                      '    #[path = "given.rs"]\n    mod other;\n}\nmod last;\n',
            "named.rs": "mod below;\n", "named/below.rs": TEST,
            "folder/mod.rs": "mod beside;\n", "folder/beside.rs": TEST,
            "type.rs": TEST, "system.rs": TEST, "last.rs": TEST,
            "outer/inner.rs": TEST, "outer/given.rs": TEST,
        }), [])

    def test_the_wrong_folder_and_a_file_below_an_unnamed_one(self):
        self.assertEqual(self.in_part({
            "lib.rs": "mod named;\nmod outer {\n    mod inner;\n}\n",
            "named.rs": "mod below;\n", "below.rs": TEST, "inner.rs": TEST,
            "lost.rs": "mod under;\n", "lost/under.rs": TEST,
        }), ["below.rs", "inner.rs", "lost.rs", "lost/under.rs"])

    def test_a_mod_line_in_a_comment_or_a_string_names_nothing(self):
        self.assertEqual(self.in_part({
            "lib.rs": "// mod one;\n/* /* */ mod two; */\nconst A: &str = \"mod three; {\";\n"
                      "const B: &str = r#\"\"mod four; {\"#;\nconst C: char = '{';\n"
                      "fn f<'a>(x: &'a str) -> &'a str { x }\nmod named;\n",
            "one.rs": TEST, "two.rs": TEST, "three.rs": TEST, "four.rs": TEST,
        }), ["four.rs", "one.rs", "three.rs", "two.rs"])

    def test_the_roots_cargo_starts_from(self):
        self.base({
            **TREE,
            PART + "Cargo.toml": '[package]\nname = "x-part"\n[[bin]]\nname = "tool"\npath = "src/tools/tool.rs"\n',
            PART + "src/tools/tool.rs": "mod of_the_tool;\n", PART + "src/tools/of_the_tool.rs": TEST,
            PART + "src/main.rs": "mod of_main;\n", PART + "src/of_main.rs": TEST,
            PART + "src/bin/one.rs": "fn main() {}\n", PART + "src/bin/two/main.rs": "mod more;\n",
            PART + "src/bin/two/more.rs": TEST,
            PART + "tests/whole.rs": 'include!("../src/shared.rs");\n', PART + "src/shared.rs": TEST,
            # Only what lies below src/ is asked about.
            PART + "data/sample.rs": TEST,
        })
        self.assertEqual(self.unnamed("--all"), [])

    def test_a_branch_answers_for_the_crates_it_changed(self):
        self.base({**TREE, "core/other/src/old.rs": TEST})
        self.assertEqual(self.unnamed("--base", "base"), [])
        # A new file without its line, not yet committed.
        self.write({PART + "src/fresh.rs": TEST})
        self.assertEqual(self.unnamed("--base", "base"), [PART + "src/fresh.rs"])
        self.commit({LIB: "mod named;\nmod fresh;\n"})
        self.assertEqual(self.unnamed("--base", "base"), [])
        # A line taken away: the branch did not touch the file it named.
        self.commit({LIB: "mod fresh;\n"})
        self.assertEqual(self.unnamed("--base", "base"), [PART + "src/named.rs"])
        self.assertEqual(self.unnamed("--all"), ["core/other/src/old.rs", PART + "src/named.rs"])
        # A file taken away, not yet committed.
        os.remove(os.path.join(self.root, "core/other/src/old.rs"))
        self.assertEqual(self.unnamed("--all"), [PART + "src/named.rs"])

    def test_the_repository_names_every_file(self):
        if not os.path.exists(os.path.join(lctest.REPO, ".git")):
            raise unittest.SkipTest("the sources are no git checkout")
        # Which files name a module is kept beside the build, by their texts,
        # so that the next run reads only those and the changed ones.
        work = os.environ.get("LIGHT_CHECKS_WORK")
        cache = os.path.join(work, "index-modules") if work else "none"
        with mock.patch.dict(os.environ, MITCAD_LIGHT_CACHE=cache):
            self.assertEqual(self.unnamed("--all", root=lctest.REPO), [])


if __name__ == "__main__":
    lctest.main()
