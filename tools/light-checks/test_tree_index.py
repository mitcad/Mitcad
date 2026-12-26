#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The word index of a tree (treeindex.py, mitcad#6777): kept for the next
run, with the texts a run read added, right for each tree that reads it,
and made anew when it cannot be read."""

import os
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402
import treeindex  # noqa: E402
import treelib  # noqa: E402

RUST = {f"core/part/src/m{number}.rs": f"pub fn made_{number}() {{}}\n" for number in range(6)}
CPP = """namespace {
bool hidden(int a) {
    return a;
}
} // namespace

struct Placed {
    int at;
};
int shared(const QString& text) {
    return other(text);
}
static int own(int a) { return a; }
int told(int a);
bool Holder::member(int a) {
    return a;
}
int spaces::inner(int a) {
    return a;
}
MACRO(entry);
"""


class TreeIndex(lctest.Case):
    def setUp(self):
        super().setUp()
        self.cache = os.path.join(self.folder, "cache")
        self.kept = (treeindex.SMALL, treeindex.ADDED, os.environ["MITCAD_LIGHT_CACHE"])
        treeindex.SMALL, treeindex.ADDED = 3, 2
        os.environ["MITCAD_LIGHT_CACHE"] = self.cache
        self.read = []
        self.reader = treeindex.READERS["rust"]
        treeindex.READERS["rust"] = lambda text: self.read.append(text) or self.reader(text)

    def tearDown(self):
        treeindex.SMALL, treeindex.ADDED, os.environ["MITCAD_LIGHT_CACHE"] = self.kept
        treeindex.READERS["rust"] = self.reader
        treeindex.KEPT.clear()
        for blobs in treelib.Blobs.made.values():
            blobs.process.stdin.close()
            blobs.process.wait()
            blobs.process.stdout.close()
        treelib.Blobs.made.clear()
        super().tearDown()

    def tree(self, rev="HEAD"):
        """A tree read as the next run would: (tree, the texts read)."""
        treeindex.KEPT.clear()
        self.read.clear()
        tree = treelib.Tree(self.root, rev)
        tree.index((".rs",))
        return tree, len(self.read)

    def having(self, tree, word):
        return sorted(tree.files_with([word], (".rs",)))

    def test_a_second_run_reads_nothing(self):
        self.base(RUST)
        tree, read = self.tree()
        self.assertEqual(read, 6)
        self.assertEqual(self.having(tree, "made_3"), ["core/part/src/m3.rs"])
        tree, read = self.tree()
        self.assertEqual(read, 0)
        self.assertEqual(self.having(tree, "made_3"), ["core/part/src/m3.rs"])
        self.assertEqual(tree.index((".rs",)).members("made_3"), [("core/part/src/m3.rs", 1, None, "pub fn made_3() {}")])

    def test_each_tree_has_its_own_texts(self):
        """What a branch changed is read and added; the base still has its
        own, and neither sees the other's."""
        self.base(RUST)
        self.tree()
        self.commit({name: text.replace("made", "changed") for name, text in list(RUST.items())[:2]})
        self.assertEqual(self.tree("HEAD")[1], 2)
        for rev, word, other in (("HEAD", "changed_1", "made_1"), ("base", "made_1", "changed_1")):
            tree, read = self.tree(rev)
            self.assertEqual(read, 0, rev)
            self.assertEqual((self.having(tree, word), self.having(tree, other)), (["core/part/src/m1.rs"], []))
            self.assertEqual(self.having(tree, "made_4"), ["core/part/src/m4.rs"])

    def test_a_worktrees_file_is_read_and_not_kept(self):
        self.base(RUST)
        self.tree()
        self.write({"core/part/src/m0.rs": "pub fn edited() {}\n", "core/part/src/new.rs": "fn fresh() {}\n",
                    "core/part/src/more.rs": "fn fresh() {}\n"})
        for _ in range(2):
            tree, read = self.tree(None)
            self.assertEqual(read, 3)
            self.assertEqual((self.having(tree, "made_0"), self.having(tree, "edited")), ([], ["core/part/src/m0.rs"]))
            self.assertEqual(self.having(tree, "fresh"), ["core/part/src/more.rs", "core/part/src/new.rs"])

    def test_a_broken_index_is_made_anew(self):
        self.base(RUST)
        self.tree()
        with open(os.path.join(self.cache, "rust.index"), "wb") as handle:
            handle.write(b"nothing of the kind")
        self.assertEqual(self.tree()[1], 6)
        self.assertEqual(self.tree()[1], 0)

    def test_an_index_of_too_many_texts_is_made_anew(self):
        self.base(RUST)
        for turn in range(5):
            self.commit({name: text + f"// {turn}\n" for name, text in RUST.items()})
            self.tree()
        self.assertLessEqual(len(treeindex.load("rust").files), 6 * (treeindex.TREES + 1))
        self.assertEqual(self.having(self.tree()[0], "made_5"), ["core/part/src/m5.rs"])

    def test_none_keeps_nothing(self):
        os.environ["MITCAD_LIGHT_CACHE"] = "none"
        self.base(RUST)
        self.assertEqual((self.tree()[1], self.tree()[1]), (6, 6))
        self.assertFalse(os.path.exists(self.cache))

    def test_the_functions_other_files_can_call(self):
        words, _ = treeindex.read_cpp(CPP)
        self.assertEqual({word for word in words if word.startswith("@d:")}, {"@d:shared", "@d:inner"})
        self.assertIn("@c:Placed", words)
        self.assertLessEqual({"@h:hidden", "@h:own", "@h:told", "@h:member"}, words)


if __name__ == "__main__":
    lctest.main()
