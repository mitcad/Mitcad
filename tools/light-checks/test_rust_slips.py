#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""rust-slips.py on the slips of the bundles in small, each beside a near
miss that is right (mitcad#6777)."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "rust-slips.py"
WORKSPACE = '[workspace]\nmembers = ["base", "part"]\n'
BASE = '[package]\nname = "x-base"\n'
PART = '[package]\nname = "x-part"\n[dependencies]\nx-base = { path = "../base" }\nserde = "1"\n'
TREE = {"core/Cargo.toml": WORKSPACE, "core/base/Cargo.toml": BASE, "core/part/Cargo.toml": PART}


class Slips(lctest.Case):
    def told(self, letter, before, after, *more):
        """The findings of one check on a branch that turns the files
        `before` into `after`."""
        self.base(dict(TREE, **before))
        self.commit(after)
        status, lines = self.check(CHECK, "--base", "base", "--checks", letter, *more)
        found = self.findings(lines)
        self.assertEqual(status, 1 if found else 0, lines)
        self.assertFalse([line for line in lines if "skipped" in line], lines)
        return found

    # -- A: bundles 1268 and 1269 -----------------------------------------

    def test_a_reexport_past_the_crate(self):
        """1268, TriangleMesh: a moved module shows a name further than
        the crate's own import of it reaches."""
        before = {"core/base/src/lib.rs": "pub mod exchange;\n", "core/base/src/exchange.rs": "pub struct Mesh;\n",
                  "core/part/src/lib.rs": "pub mod exchange;\n",
                  "core/part/src/exchange.rs": "pub(crate) use x_base::exchange::Mesh;\n"}
        found = self.told("A", before, {"core/part/src/lib.rs": "pub mod exchange;\npub mod tools;\n",
                                        "core/part/src/tools.rs": "pub use crate::exchange::Mesh;\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/tools.rs:1: A: pub use of Mesh, which is not public", found[0])

    def test_an_exported_macro_stands_at_the_crates_root(self):
        """string_serde of core/model-base: written in a module, named by
        `crate::`; one that is not exported is not there."""
        before = {"core/part/src/lib.rs": "pub mod ids;\npub mod rows;\n"}
        found = self.told("A", before, {
            "core/part/src/ids.rs": "#[doc(hidden)]\n#[macro_export]\nmacro_rules! by_text {\n    () => {};\n}\nmacro_rules! own {\n    () => {};\n}\n",
            "core/part/src/rows.rs": "pub use crate::by_text;\npub use crate::own;\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/rows.rs:2: A: crate::own leads nowhere", found[0])

    def test_a_reexport_from_the_types_own_crate(self):
        before = {"core/base/src/lib.rs": "pub mod exchange;\n", "core/base/src/exchange.rs": "pub struct Mesh;\n",
                  "core/part/src/lib.rs": "pub mod exchange;\n",
                  "core/part/src/exchange.rs": "pub(crate) use x_base::exchange::Mesh;\n"}
        self.assertEqual(self.told("A", before, {
            "core/part/src/lib.rs": "pub mod exchange;\npub mod tools;\n",
            "core/part/src/tools.rs": "pub use x_base::exchange::Mesh;\npub(crate) use crate::exchange::Mesh as Own;\n"}), [])

    def test_a_type_less_public_than_what_shows_it(self):
        """1269, InPlaceLinks: what another crate gets has a type of the
        crate's own."""
        before = {"core/part/src/lib.rs": "pub struct Doc;\npub mod links;\n",
                  "core/part/src/links.rs": "pub(crate) struct Links;\npub struct Shown;\n"}
        after = {"core/part/src/lib.rs": "pub struct Doc;\npub mod links;\nimpl Doc {\n"
                 "    pub fn links(&self) -> Option<&links::Links> { None }\n"
                 "    pub fn shown(&self) -> impl Iterator<Item = links::Shown> { std::iter::empty() }\n"
                 "    pub(crate) fn own(&self) -> Option<&links::Links> { None }\n}\n"}
        found = self.told("A", before, after)
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/lib.rs:4: A: Doc::links() shows Links, which is pub(crate)", found[0])

    def test_a_field_of_a_type_only_its_module_sees(self):
        """1268, TraceDepth: a struct the crate sees has a field of a type
        that only the module above sees; one no further seen is right."""
        lib = "pub(crate) mod cam;\n"
        cam = "pub(crate) mod trace;\nmod turn;\n"
        text = "pub(super) enum Depth { A }\npub(crate) struct Values {\n    pub depth: Depth,\n    low: Depth,\n}\n"
        found = self.told("A", {"core/part/src/lib.rs": lib}, {
            "core/part/src/lib.rs": lib, "core/part/src/cam/mod.rs": cam, "core/part/src/cam/trace.rs": text,
            "core/part/src/cam/turn.rs": text})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/cam/trace.rs:3: A: Values's depth shows Depth, which is pub(super)", found[0])

    def test_a_field_of_a_type_the_root_shows(self):
        """1269, HeldResults: Document is of a private module, and the
        crate's root shows it to all."""
        text = "pub(crate) struct Held;\npub struct Document {\n    pub held: Option<Held>,\n}\npub struct Own {\n    pub held: Held,\n}\n"
        found = self.told("A", {"core/part/src/lib.rs": "pub fn f() {}\n"}, {
            "core/part/src/lib.rs": "mod document;\npub use document::Document;\n", "core/part/src/document.rs": text})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/document.rs:3: A: Document's held shows Held, which is pub(crate)", found[0])

    def test_a_method_not_shown_to_the_other_crate(self):
        """1269, CopiedParameters::expression: moved code calls a method
        that is the model's own."""
        before = {"core/base/src/lib.rs": "pub struct Copied;\nimpl Copied {\n    pub(crate) fn expression(&self) {}\n    pub fn shown(&self) {}\n"
                  "    fn both(&self) {}\n}\n", "core/part/src/lib.rs": "\n"}
        found = self.told("A", before, {"core/part/src/lib.rs": "pub struct Own;\nimpl Own {\n    fn both(&self) {}\n}\n"
                                        "pub fn f(c: &x_base::Copied, o: Own) {\n    c.expression();\n    c.shown();\n    o.both();\n}\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/lib.rs:6: A: .expression() is not shown here (pub(crate) in core/base/src/lib.rs:3)", found[0])

    # What `Doc::mount()` gives is a Mount, whose field is an Inside.
    GIVEN = {"core/part/src/lib.rs": "pub struct Doc;\nmod mounts;\nmod shapes;\nimpl Doc {\n    pub(crate) fn mount(&self) -> shapes::Shapes { todo!() }\n}\n",
             "core/part/src/shapes.rs": "pub(crate) type Shapes = Vec<crate::mounts::Mount>;\n",
             "core/part/src/mounts.rs": "pub(crate) struct Inside;\npub struct Mount {\n    pub at: Option<Inside>,\n    low: Inside,\n}\n"}

    def test_a_type_that_only_a_function_gives(self):
        """1268, FrameInside: Mount is of a private module, and others get
        one from a function, through an alias."""
        lib = self.GIVEN["core/part/src/lib.rs"]
        found = self.told("A", self.GIVEN, {"core/part/src/lib.rs": lib.replace("pub(crate) fn", "pub fn")})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/mounts.rs:3: A: Mount's at shows Inside, which is pub(crate) and seen less far "
                      "(core/part/src/mounts.rs:1); other crates get the Mount from Doc::mount()", found[0])

    def test_a_type_shown_further_that_a_function_gives(self):
        """1268 as it was: the function stood, and the type became `pub`."""
        before = dict(self.GIVEN)
        before["core/part/src/lib.rs"] = before["core/part/src/lib.rs"].replace("pub(crate) fn", "pub fn")
        before["core/part/src/mounts.rs"] = before["core/part/src/mounts.rs"].replace("pub struct Mount", "pub(crate) struct Mount")
        found = self.told("A", before, {"core/part/src/mounts.rs": self.GIVEN["core/part/src/mounts.rs"]})
        self.assertEqual([line.split(": A: ")[0] for line in found], ["core/part/src/mounts.rs:3"], found)

    def test_a_type_that_no_other_crate_gets(self):
        """The function is the crate's own, or what it gives is `pub` to
        the last field."""
        lib, mounts = self.GIVEN["core/part/src/lib.rs"], self.GIVEN["core/part/src/mounts.rs"]
        for after in ({"core/part/src/lib.rs": lib.replace("todo!()", "Vec::new()"), "core/part/src/mounts.rs": mounts + "pub struct New;\n"},
                      {"core/part/src/lib.rs": lib.replace("pub(crate) fn", "pub fn"),
                       "core/part/src/mounts.rs": mounts.replace("pub(crate) struct", "pub struct")}):
            with self.subTest(after):
                self.setUp()
                self.assertEqual(self.told("A", self.GIVEN, after), [])

    def test_a_function_shown_further_than_its_type(self):
        """1269, ListEntry: the line with the function's `pub` changed, and
        the line with the type did not."""
        lib = "pub struct Doc;\nmod info;\nimpl Doc {\n    %s fn entry(\n        &self,\n    ) -> Option<info::Entry> { None }\n}\n"
        before = {"core/part/src/lib.rs": lib % "pub(crate)", "core/part/src/info.rs": "pub(crate) struct Entry;\n"}
        found = self.told("A", before, {"core/part/src/lib.rs": lib % "pub"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/lib.rs:6: A: Doc::entry() shows Entry, which is pub(crate)", found[0])

    # Two types with a method of one name, shown and not.
    TWO = {"core/base/src/lib.rs": "pub struct Copied { pub n: u8 }\nimpl Copied {\n    pub(crate) fn text(&self) {}\n}\n"
           "pub struct Param;\nimpl Param {\n    pub fn text(&self) {}\n}\npub struct Doc { pub copied: Copied, pub param: Param }\n"
           "impl Doc {\n    pub fn copy(&self) -> Result<Copied, String> { todo!() }\n    pub fn param(&self) -> Option<&Param> { None }\n}\n",
           "core/part/src/lib.rs": "\n"}

    def test_a_method_not_shown_of_the_type_that_is_written(self):
        """1269, `let params = self.copy_parameters(…)?; params.expression(…)`:
        a parameter of the design has an expression() that all may call."""
        found = self.told("A", self.TWO, {"core/part/src/lib.rs": (
            "use x_base::{Copied, Doc};\npub fn a(d: &Doc) -> Result<(), String> {\n    let c = d.copy()?;\n    log(&c, c.n);\n"
            "    c.text();\n    d.copied.text();\n    Ok(())\n}\npub fn b(c: &Copied) { c.text() }\nfn log(_: &Copied, _: u8) {}\n")})
        self.assertEqual([line.split(":")[1] for line in found], ["5", "6", "9"], found)
        self.assertIn(".text() is not shown here (pub(crate) in core/base/src/lib.rs:3)", found[0])

    def test_a_method_of_the_other_type(self):
        """Shown there; and where a loop, a closure, a pattern or a generic
        function gives the value, nothing is told."""
        self.assertEqual(self.told("A", self.TWO, {"core/part/src/lib.rs": (
            "use x_base::{Copied, Doc, Param};\npub fn a(d: &Doc, c: &Copied, all: &[Param]) {\n    d.param().unwrap().text();\n"
            "    d.param.text();\n    for c in all { c.text(); }\n    all.iter().for_each(|c| c.text());\n"
            "    if let Some(c) = d.param() { c.text(); }\n    match d.param() { Some(c) => c.text(), None => {} }\n"
            "    let c = Param;\n    c.text();\n    let c = pick(all);\n    c.text();\n}\nfn pick<T>(all: &[T]) -> &T { &all[0] }\n")}), [])

    def test_a_path_from_an_imported_module(self):
        """1269, `filaments::Entry` after `use crate::print_files::filaments`:
        the module does not show it, or only its own crate sees it."""
        before = {"core/base/src/lib.rs": "pub mod files;\n", "core/base/src/files.rs": "pub(crate) struct Entry;\npub struct Choice;\n",
                  "core/part/src/lib.rs": "\n"}
        found = self.told("A", before, {
            "core/part/src/lib.rs": "pub mod keys;\npub mod user;\n", "core/part/src/keys.rs": "pub use x_base::files::Choice;\n",
            "core/part/src/user.rs": "use crate::keys;\nuse x_base::files;\npub fn f(_: keys::Entry) {}\npub fn g(_: files::Entry) {}\n"
            "pub fn h(_: keys::Choice, _: files::Choice) {}\n"})
        self.assertEqual(len(found), 2, found)
        self.assertIn("core/part/src/user.rs:3: A: keys::Entry leads nowhere: no Entry there", found[0])
        self.assertIn("core/part/src/user.rs:4: A: files::Entry: Entry is not shown here (pub(crate) in core/base/src/files.rs:1)", found[1])

    def test_an_item_moved_out_of_an_imported_module(self):
        """The user's file did not change."""
        before = {"core/part/src/lib.rs": "pub mod keys;\npub mod user;\n", "core/part/src/keys.rs": "pub struct Entry;\npub struct Choice;\n",
                  "core/part/src/user.rs": "use crate::keys;\npub fn f(_: keys::Entry) {}\npub fn g(_: keys::Choice) {}\n"}
        found = self.told("A", before, {"core/part/src/keys.rs": "pub struct Choice;\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/user.rs:2: A: keys::Entry leads nowhere", found[0])

    def test_paths_from_modules_that_lead_somewhere(self):
        """A module beside a function of its name (1269, `rubber::problems`
        in a test with its own rubber()), another crate's module, a list of
        a use, a number's type."""
        self.assertEqual(self.told("A", {"core/part/src/lib.rs": "\n"}, {
            "core/part/src/lib.rs": "pub mod rubber;\nmod rubber_tests;\n", "core/part/src/rubber.rs": "pub mod law {\n    pub fn soft() {}\n}\npub fn problems() {}\n",
            "core/part/src/rubber_tests.rs": "use super::{\n    rubber::law,\n    *,\n};\nuse serde::de;\nfn rubber() -> f64 { f64::MAX }\n"
            "fn g(_: de::Error) {\n    rubber::problems();\n    law::soft();\n    rubber();\n    other::gone();\n}\n"}), [])

    def test_an_import_that_leads_nowhere(self):
        """1269 and 1272: an item moved, and code that a test and a module
        below brought still names its old place."""
        before = {"core/part/src/lib.rs": "pub mod place;\npub mod user;\n", "core/part/src/place.rs": "pub struct Source;\n",
                  "core/part/src/user.rs": "use crate::place::Source;\npub fn f(_: Source) {}\n"}
        found = self.told("A", before, {"core/part/src/lib.rs": "pub mod place;\npub mod user;\npub mod sources;\n",
                                        "core/part/src/place.rs": "pub use crate::sources::Other;\n",
                                        "core/part/src/sources.rs": "pub struct Source;\npub struct Other;\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/user.rs:1: A: crate::place::Source leads nowhere: no Source there", found[0])

    def test_a_moved_item_shown_at_its_old_place(self):
        before = {"core/part/src/lib.rs": "pub mod place;\npub mod user;\n", "core/part/src/place.rs": "pub struct Source;\n",
                  "core/part/src/user.rs": "use crate::place::Source;\npub fn f(_: Source) {}\n"}
        self.assertEqual(self.told("A", before, {
            "core/part/src/lib.rs": "pub mod place;\npub mod user;\npub mod sources;\n",
            "core/part/src/place.rs": "pub use crate::sources::*;\n",
            "core/part/src/sources.rs": "pub struct Source;\n"}), [])

    def test_a_name_not_shown_there(self):
        before = {"core/base/src/lib.rs": "pub struct Seen;\nstruct Hidden;\n", "core/part/src/lib.rs": "\n"}
        found = self.told("A", before, {"core/part/src/lib.rs": "use x_base::{Hidden, Seen};\nuse serde::Anything;\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("Hidden is not shown here (private in core/base/src/lib.rs:2)", found[0])

    # -- B: bundles 1080, 1230, 1270 --------------------------------------

    PLACED = {"core/base/src/lib.rs": "pub struct Placed {\n    pub at: f64,\n}\npub enum Way { Round { by: f64 } }\n",
              "core/part/src/lib.rs": "use x_base::{Placed, Way};\n"
              "pub fn one(o: Option<f64>) -> Placed {\n    match o {\n        Some(at) => Placed { at },\n"
              "        None => Placed { at: 0.0 },\n    }\n}\n"
              "pub fn read(p: &Placed) -> f64 {\n    let Placed { at, .. } = p;\n    *at\n}\n"
              "pub fn way() -> Way { Way::Round { by: 1.0 } }\n"}

    def test_a_field_added_and_not_given(self):
        """1080 and 1270, density: literals in another crate lack it."""
        found = self.told("B", self.PLACED, {"core/base/src/lib.rs": self.PLACED["core/base/src/lib.rs"].replace(
            "at: f64,", "at: f64,\n    pub density: f64,")})
        self.assertEqual([line.split(": ")[0] for line in found], ["core/part/src/lib.rs:4", "core/part/src/lib.rs:5"], found)
        self.assertIn("Placed without its density (core/base/src/lib.rs:1)", found[0])

    def test_a_field_the_struct_has_not(self):
        """1230, source_names: the writer forgot the field itself."""
        found = self.told("B", self.PLACED, {"core/part/src/lib.rs": self.PLACED["core/part/src/lib.rs"].replace(
            "Placed { at: 0.0 }", "Placed { at: 0.0, names: Vec::new() }")})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/lib.rs:5: B: Placed with names, which it has not", found[0])

    def test_a_variants_field(self):
        found = self.told("B", self.PLACED, {"core/base/src/lib.rs": self.PLACED["core/base/src/lib.rs"].replace(
            "Round { by: f64 }", "Round { by: f64, turns: u32 }")})
        self.assertEqual(len(found), 1, found)
        self.assertIn("Way::Round without its turns", found[0])

    def test_literals_with_a_rest_and_of_another_struct(self):
        after = {"core/base/src/lib.rs": "#[derive(Default)]\npub struct Placed {\n    pub at: f64,\n    pub density: f64,\n}\n"
                 "pub enum Way { Round { by: f64 }, Placed { by: f64 } }\n",
                 "core/part/src/lib.rs": "use x_base::Way;\npub struct Placed { at: f64 }\n"
                 "pub fn own() -> Placed { Placed { at: 1.0 } }\n"
                 "pub fn all() -> x_base::Placed { x_base::Placed { at: 1.0, ..Default::default() } }\n"
                 "pub fn way() -> Way { Way::Placed { by: 1.0 } }\n"}
        self.assertEqual(self.told("B", self.PLACED, after), [])

    # -- C: bundles 1221 and 1270 -----------------------------------------

    def test_a_value_that_hides_a_called_function(self):
        """1270: `at` of a pattern hides the test's own at()."""
        before = {"core/part/src/lib.rs": "pub enum P { Point { at: f64 } }\npub fn at(x: f64) -> f64 { x }\n"}
        text = before["core/part/src/lib.rs"]
        found = self.told("C", before, {"core/part/src/lib.rs": text + "pub fn f(p: P) -> f64 {\n    let P::Point { at } = p;\n"
                                        "    at(at)\n}\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/lib.rs:4: C: at is a value here and hides the function at() that line 5 calls", found[0])

    def test_a_value_under_another_name(self):
        before = {"core/part/src/lib.rs": "pub enum P { Point { at: f64 } }\npub fn at(x: f64) -> f64 { x }\n"}
        text = before["core/part/src/lib.rs"]
        self.assertEqual(self.told("C", before, {
            "core/part/src/lib.rs": text + "pub fn f(p: P) -> f64 {\n    let P::Point { at: place } = p;\n    at(place)\n}\n"
            "pub fn g(p: P) -> f64 {\n    let y = { let P::Point { at } = p; at };\n    at(y)\n}\n"}), [])

    # -- C: a value that is a function itself (mitcad#6863) ----------------

    STEPS = ("use std::collections::HashMap;\nuse std::sync::Arc;\npub type JsonStep = fn(&mut u8) -> Result<(), String>;\n"
             "pub type Shared = Arc<dyn Fn(&mut u8) -> Result<(), String> + Send + Sync>;\n"
             "pub struct Part { pub name: &'static str, pub step: Option<JsonStep>, pub count: Option<u8> }\n"
             "pub struct Pair(pub &'static str, pub(crate) Shared);\npub enum Way { By { step: JsonStep }, Not(u8), Two(u8, JsonStep) }\n"
             "pub static STEPS: [JsonStep; 1] = [other];\n"
             "fn other(_: &mut u8) -> Result<(), String> { Ok(()) }\nfn step(_: &mut u8) -> Result<(), String> { Ok(()) }\n"
             "fn made() -> Option<Box<dyn FnMut(&mut u8) -> Result<(), String>>> { None }\n"
             "impl Part {\n    fn own(&self) -> Result<JsonStep, String> { self.step.ok_or_else(String::new) }\n%s}\n%s")
    BODY = "{\n        step(v)?;\n    }\n    Ok(())\n}\n"

    def steps(self, head, bind, method=False):
        """The findings of a function `head` that binds `step` and calls it."""
        body = f"{head} -> Result<(), String> {{\n    {bind} {self.BODY}"
        return self.STEPS % ((body, "") if method else ("", body))

    def test_a_functions_pointer_that_is_bound_to_be_called(self):
        """The reported line of third_party/solidcraft/format.rs, the
        field's type an alias of a pointer; and the slip beside it, a field
        of the same struct that is a number."""
        text = self.STEPS % ("", (
            "pub fn run(parts: &[Part], v: &mut u8) -> Result<(), String> {\n    let already = |p: &Part| p.name.is_empty();\n"
            "    let mut run = |changes: &[Part], v: &mut u8| -> Result<(), String> {\n"
            "        for p in changes.iter().filter(|p| !already(p)) {\n            if let Some(step) = p.%s {\n"
            "                step(v)?;\n            }\n        }\n        Ok(())\n    };\n    run(parts, v)\n}\n"))
        before = {"core/part/src/lib.rs": "pub fn g() {}\n"}
        self.assertEqual(self.told("C", before, {"core/part/src/lib.rs": text % "step"}), [])
        self.write({"core/part/src/lib.rs": text.replace("Some(step) = p.%s", "Some(step) = p.count")})
        found = self.findings(self.check(CHECK, "--base", "base", "--checks", "C")[1])
        self.assertEqual(len(found), 1, found)
        self.assertIn("step is a value here and hides the function step()", found[0])

    def test_values_that_are_functions(self):
        """The ways to a written type: each is right, and the check is silent."""
        cases = [
            ("fn f(way: Way, v: &mut u8)", "if let Way::By { step } = way"),
            ("fn f(way: &Way, v: &mut u8)", "if let Way::Two(_, step) | Way::By { step, .. } = way"),
            ("fn f(p: &Part, v: &mut u8)", "if let Part { step: Some(step), .. } = p"),
            ("fn f(p: Option<&Part>, v: &mut u8)", "if let Some(step) = p.unwrap().step"),
            ("fn f(p: &Part, v: &mut u8)", "if let Some(step) = p.step.as_ref() && *v > 0"),
            ("fn f(p: &Part, v: &mut u8)", "if let Ok(step) = p.own()"),
            ("fn f(pair: Pair, v: &mut u8)", "let Pair(_, step) = pair;"),
            ("fn f(v: &mut u8)", "if let Some(step) = STEPS.get(*v as usize)"),
            ("fn f(v: &mut u8)", "if let Some(mut step) = made()"),
            ("fn f(step: Option<fn(&mut u8) -> Result<(), String>>, v: &mut u8)", "let Some(step) = step else { return Ok(()) };"),
            ("fn f<F: Fn(&mut u8) -> Result<(), String>>(step: Option<F>, v: &mut u8)", "if let Some(step) = step"),
            ("fn f(all: HashMap<String, Box<dyn Fn(&mut u8) -> Result<(), String>>>, v: &mut u8)", "if let Some(step) = all.get(\"a\")"),
            ("fn f(row: (u8, JsonStep), v: &mut u8)", "let (_, step): (u8, JsonStep) = row;"),
            ("fn f(rows: Vec<(u8, Shared)>, v: &mut u8)", "for row in &rows { let (_, step) = row; step(v)?; }"),
            ("fn f(all: Vec<Part>, v: &mut u8)", "let first = all.first().unwrap();\n    if let Some(step) = first.step"),
            ("fn f(all: Vec<Part>, v: &mut u8)", "match all.last() { Some(p) => { if let Some(step) = p.step { step(v)?; } } None => {} }"),
        ]
        files = {f"core/part/src/case{k}.rs": self.steps(*case) for k, case in enumerate(cases)}
        files["core/part/src/own.rs"] = self.steps("fn f(&self, v: &mut u8)", "if let Some(step) = self.step", True)
        files["core/part/src/lib.rs"] = "".join(f"pub mod {os.path.basename(name)[:-3]};\n" for name in sorted(files))
        self.assertEqual(self.told("C", {"core/part/src/lib.rs": "pub fn g() {}\n"}, files), [])

    def test_values_that_are_no_functions(self):
        """The same ways to a number, a list of functions, and an Option
        that is not opened: the block calls the function they hide."""
        cases = [
            ("fn f(way: Way, v: &mut u8)", "if let Way::Not(step) = way"),
            ("fn f(way: Way, v: &mut u8)", "if let Way::Two(step, _) = way"),
            ("fn f(p: &Part, v: &mut u8)", "if let Part { step, .. } = p"),
            ("fn f(pair: Pair, v: &mut u8)", "let Pair(step, ..) = pair;"),
            ("fn f(step: Option<u8>, v: &mut u8)", "let Some(step) = step else { return Ok(()) };"),
            ("fn f<F: Copy>(step: Option<F>, v: &mut u8)", "if let Some(step) = step"),
            ("fn f(row: (JsonStep, u8), v: &mut u8)", "let (_, step) = row;"),
            ("fn f(rows: Option<Vec<JsonStep>>, v: &mut u8)", "if let Some(step) = rows"),
            ("fn f(text: &str, v: &mut u8)", "if let Some(step) = text.find('a')"),
        ]
        files = {f"core/part/src/case{k}.rs": self.steps(*case) for k, case in enumerate(cases)}
        files["core/part/src/lib.rs"] = "".join(f"pub mod {os.path.basename(name)[:-3]};\n" for name in sorted(files))
        found = self.told("C", {"core/part/src/lib.rs": "pub fn g() {}\n"}, files)
        self.assertEqual([line.split(":")[0] for line in found], sorted(name for name in files if "case" in name), found)

    # -- D: bundles 1230 and 1247 -----------------------------------------

    def test_a_method_twice_for_one_type(self):
        """1230, Document::link_folder: in two files of the crate."""
        before = {"core/part/src/lib.rs": "pub struct Doc<K> { k: K }\npub mod one;\npub mod two;\n"
                  "impl<K> Doc<K> {\n    pub fn folder(&self) {}\n}\n",
                  "core/part/src/one.rs": "use crate::Doc;\nimpl<K> Doc<K> {\n    pub fn a(&self) {}\n}\n",
                  "core/part/src/two.rs": "\n"}
        found = self.told("D", before, {"core/part/src/two.rs": "use crate::Doc;\nimpl<K> Doc<K> {\n    fn folder(&self, _: u8) {}\n"
                                        "    #[cfg(test)]\n    fn a(&self) {}\n}\ntrait T { fn folder(&self); }\n"
                                        "impl<K> T for Doc<K> { fn folder(&self) {} }\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("Doc::folder is defined twice", found[0])

    def test_a_function_twice_in_a_module(self):
        before = {"core/part/src/lib.rs": "pub fn a() {}\n"}
        found = self.told("D", before, {"core/part/src/lib.rs": "pub fn a() {}\nmod inner { pub fn a() {} }\npub mod a {}\n"
                                        "#[cfg(unix)]\npub fn b() {}\n#[cfg(not(unix))]\npub fn b() {}\npub fn a(_: u8) {}\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/lib.rs:8: D: a is defined twice in one module", found[0])

    def test_a_value_that_hides_the_list(self):
        """1272, `let out = in_plane(…)` before `out.push(…)`."""
        text = ("pub fn f(all: &[f64]) -> Vec<f64> {\n    let mut out = Vec::new();\n    for x in all {\n"
                "        let %s = x * 2.0;\n        out.push(x + %s);\n    }\n    out\n}\n")
        found = self.told("C", {"core/part/src/lib.rs": "pub fn g() {}\n"}, {"core/part/src/lib.rs": text % ("out", "1.0")})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/lib.rs:4: C: out hides the list out of line 2, which line 5 means to write to", found[0])

    def test_a_value_that_is_the_list(self):
        """A list to write into, one of another name, and one read only."""
        self.assertEqual(self.told("C", {"core/part/src/lib.rs": "pub fn g() {}\n"}, {"core/part/src/lib.rs": (
            "pub fn f(all: &mut Vec<Vec<f64>>) -> Vec<f64> {\n    let mut out: Vec<f64> = Vec::new();\n    {\n"
            "        let out = &mut all[0];\n        out.push(1.0);\n    }\n    {\n        let mut out = vec![1.0];\n"
            "        out.push(2.0);\n    }\n    {\n        let out = out.len();\n        log(out);\n    }\n    out.push(3.0);\n"
            "    out\n}\nfn log(_: usize) {}\n")}), [])

    # -- D: modules of one name, each under a cfg --------------------------

    SYSTEMS = ("pub fn read() -> u8 { system::read() }\n#[cfg(unix)]\nmod system {\n    use super::Low;\n    pub fn read() -> u8 { Low::A as u8 }\n}\n"
               "#[cfg(windows)]\nmod system {\n    use super::Low;\n    #[repr(C)]\n    struct Status { a: u8 }\n    pub fn read() -> u8 { Low::A as u8 }\n%s}\n"
               "pub enum Low { A }\n")

    def test_modules_of_one_name_under_two_cfgs(self):
        """1273, memory.rs: one `mod system` a platform."""
        before = {"core/part/src/lib.rs": "pub fn g() {}\n"}
        self.assertEqual(self.told("ADF", before, {"core/part/src/lib.rs": self.SYSTEMS % ""}), [])

    def test_a_slip_in_one_of_them(self):
        found = self.told("DF", {"core/part/src/lib.rs": "pub fn g() {}\n"}, {"core/part/src/lib.rs": self.SYSTEMS %
                          "    pub fn read() -> u8 { 2 }\n    pub fn other(_: Unknown) {}\n"})
        self.assertEqual(len(found), 2, found)
        self.assertTrue(any("read is defined twice in one module" in line for line in found), found)
        self.assertTrue(any("Unknown is not known here" in line for line in found), found)

    # -- E: bundles 1222, 1229, 1268 --------------------------------------

    CALLS = {"core/base/src/lib.rs": "pub enum Turn { Right, Left }\npub struct Plan;\nimpl Plan {\n"
             "    pub fn layout(&self, a: u8, b: u8) {}\n    pub fn gone(&self) {}\n}\npub fn free(a: u8) {}\n",
             "core/part/src/lib.rs": "use x_base::{Plan, Turn, free};\npub fn f(p: &Plan) -> Turn {\n    p.layout(1, 2);\n"
             "    Plan::layout(p, 1, 2);\n    free(3);\n    Turn::Right\n}\n"}

    def test_calls_in_the_old_way(self):
        """1222, a method's new parameter; 1268, SpindleDirection's
        renamed variant."""
        found = self.told("E", self.CALLS, {"core/base/src/lib.rs": self.CALLS["core/base/src/lib.rs"].replace(
            "b: u8)", "b: u8, c: Option<u8>)").replace("Right", "Clockwise").replace("free(a: u8)", "free()")})
        self.assertEqual(sorted(line.split(":")[1] for line in found), ["3", "4", "5", "6"], found)
        self.assertTrue(any("Turn has no Right" in line for line in found), found)
        self.assertTrue(any(".layout() is given 2, as it took before, but takes 3" in line for line in found), found)

    def test_a_method_that_is_gone(self):
        before = dict(self.CALLS)
        before["core/part/src/lib.rs"] += "pub fn g(p: &Plan) { p.gone() }\n"
        found = self.told("E", before, {"core/base/src/lib.rs": self.CALLS["core/base/src/lib.rs"].replace("gone", "kept")})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/lib.rs:8: E: .gone(): no method of this name is left", found[0])

    def test_a_value_whose_declaration_is_gone(self):
        """1229, numbers: one side renamed it, the other's lines use it."""
        before = {"core/part/src/lib.rs": "pub fn f() -> u8 {\n    let numbers = 1;\n    numbers\n}\n"}
        found = self.told("E", before, {"core/part/src/lib.rs": "pub fn f() -> u8 {\n    let chosen = 1;\n    chosen + numbers\n}\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/lib.rs:3: E: f() uses numbers, whose declaration it has no more", found[0])

    def test_calls_in_the_new_way(self):
        after = {"core/base/src/lib.rs": self.CALLS["core/base/src/lib.rs"].replace("b: u8)", "b: u8, c: impl Fn(u8, u8) -> u8)"),
                 "core/part/src/lib.rs": "use x_base::{Plan, Turn, free};\nstruct Page;\nimpl Page { fn layout(&self, a: u8, b: u8) {} }\n"
                 "pub fn f(p: &Plan) -> Turn {\n    p.layout(1, 2, |a, b| a + b);\n    Page.layout(1, 2);\n"
                 "    Plan::layout(p, 1, 2, move |a: u8, b| { a.max(b) });\n    free(Vec::<(u8, u8)>::new().len() as u8);\n"
                 "    for numbers in [1, 2] { free(numbers) }\n    Turn::Left\n}\n"}
        self.assertEqual(self.told("E", self.CALLS, after), [])

    def test_a_value_a_pattern_binds(self):
        """1257: a `match` arm's own name, before a rest."""
        before = "pub enum E { C { a: u8, curves: u8, z: u8 } }\npub fn f(e: E) -> u8 {\n    let curves = 1;\n    curves\n}\n"
        after = before.replace("    let curves = 1;\n    curves\n", "    match e {\n        E::C { a, curves, .. } => { curves + a }\n    }\n")
        self.assertEqual(self.told("E", {"core/part/src/lib.rs": before}, {"core/part/src/lib.rs": after}), [])

    def test_commas_that_part_no_arguments(self):
        """A closure's return type and a type's own arguments."""
        lib = "pub fn run(a: u8, f: impl Fn(u8) -> Result<u8, u8>) {}\npub fn one(a: u8) {}\n"
        calls = "pub fn g() {\n    run(1, |t| -> Result<u8, u8> { Ok(t) });\n    one(<Pair<u8, u8> as Low>::low());\n    one(1, 2);\n}\n"
        found = self.told("E", {"core/part/src/lib.rs": lib}, {"core/part/src/lib.rs": lib + calls})
        self.assertEqual([line.split(":")[1] for line in found], ["6"], found)

    HELD = ("use std::sync::Arc;\npub struct Body;\npub struct Doc;\nimpl Doc {\n    pub fn body(&self, n: u8) -> Result<%s, String> { todo!() }\n}\n"
            "pub fn holes(body: &Body, n: u8) -> u8 { n }\n")

    def test_what_a_question_mark_gives_from_an_arc(self):
        """1272, `holes_on(&self.body_geometry(body)?, …)`."""
        for given, count in (("Arc<Body>", 1), ("Body", 0)):
            with self.subTest(given):
                self.setUp()
                found = self.told("E", {"core/part/src/lib.rs": self.HELD % given}, {"core/part/src/lib.rs": self.HELD % given
                                  + "pub fn f(doc: &Doc) -> Result<u8, String> {\n    Ok(holes(&doc.body(1)?, 2))\n}\n"})
                self.assertEqual(len(found), count, found)
                if count:
                    self.assertIn("core/part/src/lib.rs:9: E: &body(…)? is a &Arc<Body>, but holes() takes a &Body", found[0])

    def test_an_arc_that_is_held_or_asked_for(self):
        text = self.HELD % "Arc<Body>" + "pub fn shared(body: &Arc<Body>) {}\npub fn any<T>(body: &T) {}\n"
        self.assertEqual(self.told("E", {"core/part/src/lib.rs": text}, {"core/part/src/lib.rs": text
                         + "pub fn f(doc: &Doc) -> Result<u8, String> {\n    let body = doc.body(1)?;\n    shared(&doc.body(1)?);\n"
                         "    any(&doc.body(1)?);\n    Ok(holes(&body, 2))\n}\n"}), [])

    # -- L: bundles 1269, 1274 ---------------------------------------------

    def test_a_method_on_a_number_without_a_type(self):
        """1274, `(root + 4).checked_add(…)`; 1269, `(force / resistance).sqrt()`."""
        found = self.told("L", {"core/part/src/lib.rs": "pub fn g() {}\n"}, {"core/part/src/lib.rs": (
            "pub fn f(plain: bool) -> Option<usize> {\n    let mut root = if plain { 12 } else { 16 };\n    if !plain {\n"
            "        root = (root + 4).checked_add(3)?;\n    }\n    Some(root)\n}\n"
            "pub fn h() -> f64 {\n    let (force, resistance) = (0.0025, 1.0);\n    g(force as f32);\n    (force / resistance).sqrt()\n}\n"
            "pub fn g(_: f32) {}\n")})
        self.assertEqual([line.split(":")[1] for line in found], ["4", "11"], found)
        self.assertIn("L: .checked_add() is called on root + 4, a number whose type nothing names yet", found[0])

    def test_numbers_that_have_a_type(self):
        """Named at the `let`, by a suffix, or by an earlier use; a method
        that needs none."""
        self.assertEqual(self.told("L", {"core/part/src/lib.rs": "pub fn g() {}\n"}, {"core/part/src/lib.rs": (
            "pub fn f(all: &[f64]) -> f64 {\n    let a: f64 = 2.0;\n    let b = 2.0_f64;\n    let c = 2.0;\n    let d = all[0] + c;\n"
            "    let e = 3;\n    let n = e.max(4).to_string();\n    let g = 1.0;\n    a.sqrt() + b.sqrt() + c.sqrt() + (d + g).sqrt()\n}\n")}), [])

    # -- F: a missing use --------------------------------------------------

    def test_a_type_without_its_use(self):
        """1269, Document: moved code without the import."""
        before = {"core/base/src/lib.rs": "pub struct Doc;\npub fn made() -> Doc { Doc }\n", "core/part/src/lib.rs": "\n"}
        found = self.told("F", before, {"core/part/src/lib.rs": "use x_base::made;\npub fn f() -> Doc { made() }\npub fn g() { left() }\n"})
        self.assertEqual(len(found), 2, found)
        self.assertIn("core/part/src/lib.rs:2: F: Doc is not known here", found[0])
        self.assertIn("core/part/src/lib.rs:3: F: left() is not known here", found[1])

    def test_names_that_are_known_another_way(self):
        before = {"core/base/src/lib.rs": "pub struct Doc;\npub enum Way { Up }\n", "core/part/src/lib.rs": "\n"}
        self.assertEqual(self.told("F", before, {
            "core/part/src/lib.rs": "use x_base::*;\npub fn f<Shape: Clone>(s: Shape, call: impl Fn()) -> Doc {\n    use Way::*;\n"
            "    enum Own { Text(String) }\n    call();\n    let _ = (Up, s.clone(), Own::Text(String::new()));\n    Doc\n}\n"
            "mod tests {\n    use super::*;\n    fn g() -> Option<Doc> { Some(Doc) }\n}\n"
            "/// Unknown(1) in a comment, \"Unknown\" in a text.\npub const T: &str = \"Unknown(1)\";\n"}), [])

    # -- I: bundle 1268 ----------------------------------------------------

    def test_eq_over_a_number(self):
        """1268, VibrationQuantity: also through a type it holds."""
        before = {"core/part/src/lib.rs": "\n"}
        found = self.told("I", before, {"core/part/src/lib.rs": "#[derive(Clone, PartialEq, Eq)]\nenum Quantity {\n    Whole,\n    At(f64),\n}\n"
                                        "#[derive(PartialEq)]\nstruct Inner { x: f32 }\n#[derive(PartialEq, Eq)]\nstruct Outer { inner: Vec<Inner> }\n"})
        self.assertEqual(len(found), 2, found)
        self.assertIn("core/part/src/lib.rs:2: I: Quantity derives Eq, but holds a number that has none (Quantity > f64)", found[0])
        self.assertIn("Outer > Inner > f32", found[1])

    def test_eq_over_a_function_of_numbers(self):
        before = {"core/part/src/lib.rs": "\n"}
        self.assertEqual(self.told("I", before, {
            "core/part/src/lib.rs": "#[derive(PartialEq, Eq)]\nstruct A { f: fn(f64) -> f64, bits: u64, b: B }\n#[derive(PartialEq)]\n"
            "struct B { x: f64 }\nimpl Eq for B {}\n#[derive(PartialEq)]\nstruct C { x: f64 }\n"}), [])

    # -- J: bundle 1217 ----------------------------------------------------

    READ = {"core/base/src/lib.rs": "pub enum Read {\n    Faces,\n    Edges(u8),\n}\n",
            "core/part/src/lib.rs": "use x_base::Read;\npub fn f(r: &Read) -> u8 {\n    match r {\n        Read::Faces => 1,\n"
            "        Read::Edges(n) if *n > 3 => 2,\n        Read::Edges(_) => 3,\n    }\n}\n"
            "pub fn g(r: Option<Read>) -> u8 {\n    match r {\n        Some(Read::Faces) => { 1 }\n        Some(_) | None => 2,\n    }\n}\n"}

    def test_a_variant_without_its_arm(self):
        """1217, Read::Profiles: one side the variant, the other the match."""
        found = self.told("J", self.READ, {"core/base/src/lib.rs": "pub enum Read {\n    Faces,\n    Edges(u8),\n    Profiles,\n}\n"})
        self.assertEqual(len(found), 1, found)
        self.assertIn("core/part/src/lib.rs:3: J: this match over Read has no arm for Profiles", found[0])

    def test_a_match_with_a_wildcard(self):
        after = {"core/base/src/lib.rs": "pub enum Read {\n    Faces,\n    Edges(u8),\n    Profiles,\n}\n",
                 "core/part/src/lib.rs": "use x_base::Read;\npub fn f(r: &Read) -> u8 {\n    match r {\n        Read::Faces => 1,\n"
                 "        ref other => other.n(),\n    }\n}\npub fn h(r: &Read) -> u8 {\n"
                 "    match r {\n        Read::Faces | Read::Profiles => 1 | 2,\n        Read::Edges(n) => *n,\n    }\n}\n"}
        self.assertEqual(self.told("J", self.READ, after), [])

    # -- Y: bundles 1268 and 1324 -----------------------------------------

    API = {"core/base/src/lib.rs": "pub struct Document<K> { k: K }\nimpl<K> Document<K> {\n    pub fn new(k: K) -> Self { Document { k } }\n}\n"
           "pub trait DocumentApi<K> {\n    fn command(&mut self, json: &str) -> String;\n    fn query(&self, json: &str) -> String;\n}\n",
           "core/part/src/lib.rs": "\n"}
    ASKS = "use x_base::{Document%s};\npub fn f(doc: &mut Document<u8>) {\n    doc.command(\"{}\");\n    doc.query(\"{}\");\n}\n" \
           "fn made() -> Document<u8> { Document::new(1) }\npub fn g() {\n    let own = made();\n    own.query(\"{}\");\n}\n"

    def test_a_documents_call_without_the_trait(self):
        """1324, a new test; and a `use` taken away, the calls left."""
        before = dict(self.API, **{"core/part/src/lib.rs": "pub mod a;\npub mod b;\n", "core/part/src/a.rs": self.ASKS % ", DocumentApi",
                                   "core/part/src/b.rs": "\n"})
        found = self.told("Y", before, {"core/part/src/a.rs": self.ASKS % "", "core/part/src/b.rs": self.ASKS % ""})
        self.assertEqual(len(found), 4, found)
        self.assertIn("core/part/src/a.rs:3: Y: doc.command() without `use mitcad_model_api::DocumentApi`", found[0])
        self.assertIn("core/part/src/a.rs:9: Y: own.query()", found[1])
        self.assertIn("core/part/src/b.rs:3: Y: doc.command()", found[2])

    def test_a_document_of_another_crate(self):
        """The bridge's own Document has a query() and no kernel; it makes
        no other Document's call right."""
        files = {"core/part/src/lib.rs": "pub mod a;\npub mod b;\n", "core/part/src/a.rs": self.ASKS % "",
                 "core/part/src/b.rs": "pub struct Document {\n    n: u8,\n}\nimpl Document {\n    pub fn new(n: u8) -> Self { Document { n } }\n"
                 "    pub fn query(&self, json: &str) {}\n}\npub fn f() {\n    let doc = Document::new(1);\n    doc.query(\"\");\n}\n"}
        found = self.told("Y", self.API, files)
        self.assertEqual(len(found), 2, found)
        self.assertTrue(all("core/part/src/a.rs:" in line for line in found), found)

    def test_a_call_that_has_its_trait(self):
        """Imported by name, by `*`, as `_` or in the function; a value of
        another type; a name that hides the document."""
        self.assertEqual(self.told("Y", self.API, {
            "core/part/src/lib.rs": "pub mod a;\npub mod b;\npub mod c;\npub mod d;\n", "core/part/src/a.rs": self.ASKS % ", DocumentApi",
            "core/part/src/b.rs": (self.ASKS % "").replace("{Document}", "*") + "mod tests {\n    use super::*;\n    fn h(doc: &Document<u8>) { doc.query(\"\"); }\n}\n",
            "core/part/src/c.rs": self.ASKS % ", DocumentApi as _",
            "core/part/src/d.rs": "use x_base::Document;\npub fn f(doc: &mut Document<u8>, db: &Db) {\n    use x_base::DocumentApi;\n    doc.query(\"\");\n    db.query(\"\");\n}\n"
            "pub fn g(doc: &Document<u8>) {\n    let doc = Db::open();\n    doc.query(\"\");\n    let _ = \"doc.query(1)\";\n}\n"
            # A name of its own: a name's first call in a module is the one looked at.
            "pub fn h(raw: &Document<u8>) {\n    let _ = (br#\"\" raw.query(1)\"#, r\"\\\", \"raw.query(1)\", \"\\\" raw.query(1)\", '\"', \"raw.query(1)\");\n}\n"}), [])

    # -- what a change did not touch --------------------------------------

    def test_a_slip_the_base_has_is_not_told(self):
        before = {"core/part/src/lib.rs": "use crate::nothing::Here;\npub fn f() {}\n"}
        self.assertEqual(self.told("A", before, {"core/part/src/lib.rs": "use crate::nothing::Here;\npub fn f() {}\npub fn g() {}\n"}), [])


if __name__ == "__main__":
    lctest.main()
