#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""query-commands.py on a fixture API and on this repository's own (mitcad#6633)."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "query-commands.py"
SRC = "core/model-api/src/"
LIB = """
mod book;
mod range;
use self::range::RangeOps;
pub trait DocumentApi<K: Kernel> {
    fn command(&mut self, json: &str) -> Result<String, ApiError>;
    fn query(&self, json: &str) -> Result<String, ApiError>;
}
impl<K: Kernel> DocumentApi<K> for Document<K> {
    fn command(&mut self, json: &str) -> Result<String, ApiError> {
        self.run_command(json)
    }
    fn query(&self, json: &str) -> Result<String, ApiError> {
        match read(json) {
            Query::Book(query) => book::sheets(self, &query),
            Query::Range => self.range_json(),
        }
    }
}
"""
# The two queries as they were, each through a copy of the design.
BOOK = """
use super::DocumentApi;
pub(crate) fn sheets<K: Kernel>(doc: &Document<K>, query: &Sheets) -> Result<String, ApiError> {
    let mut copy = doc.fork().unwrap();
    copy.command(&query.export())
}
"""
RANGE = """
use super::DocumentApi;
pub(crate) trait RangeOps { fn range_json(&self) -> Result<String, ApiError>; }
impl<K: Kernel> RangeOps for Document<K> {
    fn range_json(&self) -> Result<String, ApiError> { at_value(self) }
}
fn at_value<K: Kernel>(doc: &Document<K>) -> Result<String, ApiError> {
    doc.fork().unwrap().run_command("set")
}
"""
BOOK_WORK = """
use super::drawing::DrawingOps;
pub(crate) fn sheets<K: Kernel>(doc: &Document<K>, query: &Sheets) -> Result<String, ApiError> {
    doc.fork().unwrap().export_drawing(query)
}
"""
RANGE_WORK = RANGE.replace('.run_command("set")', ".try_value(1.0)")


class QueryCommands(lctest.Case):
    def reported(self, files):
        self.write({SRC + name: text for name, text in files.items()})
        status, lines = self.check(CHECK, "--all")
        found = self.findings(lines)
        self.assertEqual(status, 1 if found else 0, lines)
        return found

    def test_a_query_that_calls_a_command_is_refused(self):
        found = self.reported({"lib.rs": LIB, "book.rs": BOOK, "range.rs": RANGE})
        self.assertEqual(len(found), 2, found)
        self.assertIn(SRC + "book.rs:5: `command` runs a command in a query (query → sheets)", found[0])
        self.assertIn(SRC + "range.rs:8: `run_command` runs a command in a query (query → range_json → at_value)",
                      found[1])

    def test_a_query_that_does_the_work_itself_passes(self):
        self.assertEqual(self.reported({"lib.rs": LIB, "book.rs": BOOK_WORK, "range.rs": RANGE_WORK}), [])

    def test_what_only_commands_and_tests_call_may_run_commands(self):
        spare = "fn casework<K: Kernel>(doc: &mut Document<K>) { doc.run_command(\"add\"); }\n"
        tests = "#[cfg(test)]\nmod tests {\n    fn sheets() { doc.command(\"x\"); }\n}\n"
        self.assertEqual(self.reported({"lib.rs": LIB, "book.rs": BOOK_WORK + spare + tests,
                                        "range.rs": RANGE_WORK}), [])

    def test_a_method_is_followed_on_the_types_a_query_names(self):
        builder = ("pub struct Builder<'a, K: Kernel> { doc: &'a mut Document<K> }\n"
                   "impl<K: Kernel> Builder<'_, K> { fn add(&mut self) { self.doc.run_command(\"add\"); } }\n")
        listed = BOOK_WORK.replace("doc.fork()", "list.add(1); doc.fork()")
        built = listed.replace("list.add", "Builder { doc }.add")
        files = {"lib.rs": LIB, "range.rs": RANGE_WORK, "builder.rs": builder}
        self.assertEqual(self.reported({**files, "book.rs": listed}), [])
        self.assertEqual(len(self.reported({**files, "book.rs": built})), 1)

    def test_only_a_branch_that_changed_the_api_is_read(self):
        self.base({SRC + "lib.rs": LIB, SRC + "book.rs": BOOK, SRC + "range.rs": RANGE_WORK})
        self.commit({"docs/a.md": "\n"})
        self.assertEqual(self.check(CHECK, "--base", "base")[0], 0)
        self.commit({SRC + "range.rs": RANGE_WORK + "\n"})
        self.assertEqual(self.check(CHECK, "--base", "base")[0], 1)

    def test_this_repositorys_queries_run_no_command(self):
        status, lines = self.check(CHECK, "--all", root=lctest.REPO)
        self.assertEqual(status, 0, lines)
        # The way from the queries is followed: most of them are reached.
        reached = next(int(line.split()[1]) for line in lines if "followed from its queries" in line)
        self.assertGreater(reached, 1000, lines)


if __name__ == "__main__":
    lctest.main()
