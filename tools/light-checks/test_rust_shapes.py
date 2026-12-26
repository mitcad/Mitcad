#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""rust-slips.py on code in the shape that a change elsewhere has altered
(mitcad#6881): a moved field (M), a tuple with more values (N), a #[path]
line alone (O), a method another module may not call (A), a method in two
files (D); each beside a near miss that is right."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "rust-slips.py"
TREE = {"core/Cargo.toml": '[workspace]\nmembers = ["part"]\n', "core/part/Cargo.toml": '[package]\nname = "x-part"\n'}
OUTPUT = """pub struct Output {
    pub sketch: Option<u8>,
    /// What it measured.
    pub measured: Vec<(u32, f64)>,
}
pub struct Point {
    pub measured: Vec<(u32, f64)>,
    pub at: f64,
}
pub fn first(output: &Output) -> usize {
    output.measured.len()
}
pub mod places;
"""
MOVED = OUTPUT.replace("    /// What it measured.\n    pub measured: Vec<(u32, f64)>,\n", "    pub extras: Extras,\n").replace(
    "pub mod places;", "pub struct Extras {\n    pub measured: Vec<(u32, f64)>,\n}\npub mod places;").replace(
    "output.measured.len()", "output.extras.measured.len()")
COPIES = """pub struct Copies {
    pub threaded: Vec<(u8, u16)>,
    pub other: Vec<(u8, u16)>,
}
pub fn pair() -> Option<(u8, u16)> {
    None
}
pub mod places;
"""
WIDER = COPIES.replace("threaded: Vec<(u8, u16)>", "threaded: Vec<(u8, u16, Box<(u8, u8)>)>").replace(
    "pair() -> Option<(u8, u16)>", "pair() -> Option<(u8, u16, u32)>")


class Shapes(lctest.Case):
    def told(self, letter, before, work, target=None):
        """The findings on a branch with the files `work`, whose target has
        `target` more since it was cut."""
        self.base(dict(TREE, **before))
        if target:
            self.git("checkout", "-q", "base")
            self.commit(target)
            self.git("checkout", "-q", "work")
        self.commit(work)
        status, lines = self.check(CHECK, "--base", "base", "--checks", letter)
        found = self.findings(lines)
        self.assertEqual(status, 1 if found else 0, lines)
        self.assertFalse([line for line in lines if "skipped" in line], lines)
        return found

    # -- M ----------------------------------------------------------------

    READS = """use crate::{Output, Point};
pub fn measured(all: &[Option<Output>], points: &[Point]) -> usize {
    let mut out = 0;
    for one in all {
        let Some(output) = one else {
            continue;
        };
        if output.sketch.is_some() {
            out += output%s.measured.iter().count();
        }
    }
    for point in points {
        out += point.measured.len() + point.at as usize;
    }
    out
}
"""

    def test_m_a_field_read_where_it_was(self):
        """1277, output.measured: dev moved it into the extras after the
        branch was cut, which compiles alone."""
        found = self.told("M", {"core/part/src/lib.rs": OUTPUT, "core/part/src/places.rs": "\n"},
                          {"core/part/src/places.rs": self.READS % ""}, {"core/part/src/lib.rs": MOVED})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/places.rs:9: M: output.measured: measured has moved to Extras, read it as "
                      "output.extras.measured", found[0])

    def test_m_a_field_read_at_its_new_place(self):
        """Also another struct's field of the name, and a method."""
        found = self.told("M", {"core/part/src/lib.rs": OUTPUT, "core/part/src/places.rs": "\n"},
                          {"core/part/src/lib.rs": MOVED, "core/part/src/places.rs": self.READS % ".extras"})
        self.assertEqual(found, [])

    def test_m_a_struct_the_target_has_not(self):
        """1277, seen.measured: the branch's own struct has the field."""
        own = "pub struct Seen {\n    pub measured: Vec<(u32, f64)>,\n    pub sketch: u8,\n}\n"
        found = self.told("M", {"core/part/src/lib.rs": OUTPUT, "core/part/src/places.rs": "\n"},
                          {"core/part/src/places.rs": own + "pub fn held(all: &[Seen]) -> bool {\n"
                           "    all.iter().any(|seen| seen.sketch > 1 && seen.measured.is_empty())\n}\n"},
                          {"core/part/src/lib.rs": MOVED})
        self.assertEqual(found, [])

    def test_m_a_file_the_branch_only_moved(self):
        """1278: the merge follows the file and brings the target's lines."""
        before = {"core/part/src/lib.rs": OUTPUT, "core/part/src/places.rs": self.READS % ""}
        self.base(dict(TREE, **before))
        self.git("checkout", "-q", "base")
        self.commit({"core/part/src/lib.rs": MOVED, "core/part/src/places.rs": self.READS % ".extras"})
        self.git("checkout", "-q", "work")
        self.git("mv", "core/part/src/places.rs", "core/part/src/spots.rs")
        self.commit({"core/part/src/lib.rs": OUTPUT.replace("mod places;", "mod spots;")})
        status, lines = self.check(CHECK, "--base", "base", "--checks", "M")
        self.assertEqual((status, self.findings(lines)), (0, []), lines)

    def test_m_a_place_the_branchs_own_move_forgot(self):
        found = self.told("M", {"core/part/src/lib.rs": OUTPUT, "core/part/src/places.rs": self.READS % ""},
                          {"core/part/src/lib.rs": MOVED})
        self.assertEqual(len(found), 1, found)

    # -- N ----------------------------------------------------------------

    TAKES = """use crate::{Copies, pair};
pub fn own(copies: &Copies, body: u8) -> bool {
    let (Some((a, _%s)), first) = (pair(), 1) else {
        return false;
    };
    if let Some((b, _%s)) = pair() {
        return a == b;
    }
    for (on, _) in &copies.other {
        drop(on);
    }
    copies
        .threaded
        .iter()
        .any(|(on, _threaded%s)| *on == body)
}
"""

    def test_n_a_tuple_taken_apart_as_it_was(self):
        """1280, `|(on, threaded)|` over what holds three values now; and
        the same of what a function gives."""
        found = self.told("N", {"core/part/src/lib.rs": COPIES, "core/part/src/places.rs": "\n"},
                          {"core/part/src/places.rs": self.TAKES % ("", "", "")}, {"core/part/src/lib.rs": WIDER})
        self.assertEqual([line.split(": N: ")[0] for line in found], ["core/part/src/places.rs:6", "core/part/src/places.rs:15"], found)
        self.assertIn("pair() gives 3 values together now, not 2", found[0])
        self.assertIn("threaded gives 3 values together now, not 2", found[1])

    def test_n_a_tuple_taken_apart_as_it_is(self):
        """Also one with a rest, and another field that kept its two."""
        found = self.told("N", {"core/part/src/lib.rs": COPIES, "core/part/src/places.rs": "\n"},
                          {"core/part/src/places.rs": self.TAKES % (", _", ", ..", ", _")}, {"core/part/src/lib.rs": WIDER})
        self.assertEqual(found, [])

    def test_n_a_name_that_holds_two_kinds(self):
        """Which of the two is read, the text does not say."""
        both = "pub struct Others {\n    pub threaded: Vec<(u8, u16)>,\n}\n"
        found = self.told("N", {"core/part/src/lib.rs": COPIES + both, "core/part/src/places.rs": "\n"},
                          {"core/part/src/places.rs": "use crate::Others;\npub fn own(others: &Others) -> bool {\n"
                                                      "    others.threaded.iter().any(|(a, _)| *a == 1)\n}\n"},
                          {"core/part/src/lib.rs": WIDER + both})
        self.assertEqual(found, [])

    # -- O ----------------------------------------------------------------

    def test_o_a_path_line_without_its_module(self):
        """1276: the merge kept the line and moved its `mod`."""
        found = self.told("O", {"core/part/src/lib.rs": "#[path = \"parts/a.rs\"]\nmod a;\n", "core/part/src/parts/a.rs": "\n"}, {
            "core/part/src/lib.rs": "#[path = \"parts/a.rs\"]\n\n/// What one is to get.\npub struct New;\n#[path = \"parts/a.rs\"]\nmod a;\n"
                                    "#[path = \"parts/b.rs\"]\nmod b;\n"})
        self.assertEqual(len(found), 2, found)
        self.assertIn("core/part/src/lib.rs:1: O: a #[path] line without the `mod` it belongs to", found[0])
        self.assertIn("core/part/src/lib.rs:8: O: mod b: its #[path] leads to core/part/src/parts/b.rs, which is not there", found[1])

    def test_o_a_file_that_is_gone(self):
        self.base(dict(TREE, **{"core/part/src/lib.rs": "#[path = \"parts/a.rs\"]\nmod a;\n", "core/part/src/parts/a.rs": "\n"}))
        self.git("rm", "-q", "core/part/src/parts/a.rs")
        self.commit({})
        status, lines = self.check(CHECK, "--base", "base", "--checks", "O")
        self.assertEqual((status, len(self.findings(lines))), (1, 1), lines)

    def test_o_path_lines_that_lead_somewhere(self):
        found = self.told("O", {"core/part/src/lib.rs": "\n"}, {
            "core/part/src/lib.rs": "// #[path = \"none.rs\"]\n#[path = \"parts/a.rs\"]\n// Why it is there.\n#[cfg(test)]\npub(crate) mod a;\n"
                                    "#[cfg_attr(windows, path = \"parts/b.rs\")]\nmod b;\n",
            "core/part/src/parts/a.rs": "\n", "core/part/src/parts/b.rs": "\n", "core/part/src/b.rs": "\n"})
        self.assertEqual(found, [])

    # -- A and D, across the files of a crate ------------------------------

    MAP = "pub struct Map;\nimpl Map {\n    pub(super) fn distance_at(&self) -> f64 {\n        1.0\n    }\n}\n"

    def test_a_method_that_its_pub_super_keeps_away(self):
        """1276, distance_at: pub(super) in sheet/folded, called in sheet."""
        files = {"core/part/src/lib.rs": "pub mod folded;\npub mod pick;\n", "core/part/src/folded.rs": "pub mod map;\n",
                 "core/part/src/folded/map.rs": self.MAP, "core/part/src/pick.rs": "\n"}
        found = self.told("A", files, {"core/part/src/pick.rs": "pub fn pick(map: &crate::folded::map::Map) -> f64 {\n    map.distance_at()\n}\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/pick.rs:2: A: .distance_at() is not shown here (pub(super) in core/part/src/folded/map.rs:3)", found[0])

    def test_a_method_called_where_its_pub_super_reaches(self):
        files = {"core/part/src/lib.rs": "pub mod folded;\n", "core/part/src/folded.rs": "pub mod map;\npub mod pick;\n",
                 "core/part/src/folded/map.rs": self.MAP, "core/part/src/folded/pick.rs": "\n"}
        self.assertEqual(self.told("A", files, {
            "core/part/src/folded/pick.rs": "pub fn pick(map: &super::map::Map) -> f64 {\n    map.distance_at()\n}\n"}), [])

    IMPORTER = "pub struct Importer<'a, K> {\n    pub kernel: &'a K,\n}\npub trait Kernel {}\npub mod ahead;\n" \
               "impl<'a, K: Kernel> Importer<'a, K> {\n    fn start(&mut self) {}\n}\n"

    def test_d_a_method_in_two_files_of_the_crate(self):
        """1277, Importer::start: in lib.rs and in ahead.rs."""
        found = self.told("D", {"core/part/src/lib.rs": self.IMPORTER, "core/part/src/ahead.rs": "\n"}, {
            "core/part/src/ahead.rs": "use crate::Importer;\nimpl<K: crate::Kernel> Importer<'_, K> {\n    pub(crate) fn start(&mut self, k: usize) {\n"
                                      "        drop(k);\n    }\n}\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("Importer::start is defined twice (first in core/part/src/ahead.rs:3)", found[0])

    def test_d_a_method_of_two_types_and_of_a_trait(self):
        found = self.told("D", {"core/part/src/lib.rs": self.IMPORTER, "core/part/src/ahead.rs": "\n"}, {
            "core/part/src/ahead.rs": "pub struct Importer;\nimpl Importer {\n    pub fn start(&mut self) {}\n}\npub trait Starts {\n    fn start(&mut self);\n}\n"
                                      "impl<K> Starts for crate::Importer<'_, K> {\n    fn start(&mut self) {}\n}\n"})
        self.assertEqual(found, [])


if __name__ == "__main__":
    lctest.main()
