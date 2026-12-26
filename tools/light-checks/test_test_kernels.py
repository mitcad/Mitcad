#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""test-kernels.py on fixture sources and on this repository's own (mitcad#6630)."""

import os
import re
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lctest  # noqa: E402

CHECK = "test-kernels.py"
SOURCE = "core/model-tests/area/src/some_tests.rs"
LISTED = "core/import-replay/src/geometric.rs"
OWN = "struct Own(MockKernel);\n\nimpl Kernel for Own {\n    type Shape = MockShape;\n}\n"


class TestKernels(lctest.Case):
    def found(self, source, name=SOURCE):
        """The (line, type) of each kernel found in this source."""
        self.write({name: source})
        status, lines = self.check(CHECK, "--files", name)
        found = [re.match(r"[^:]+:(\d+): (\w+) is a kernel of its own", line) for line in self.findings(lines)]
        self.assertEqual(status, 1 if found else 0, lines)
        return [(int(match.group(1)), match.group(2)) for match in found]

    def test_a_kernel_of_a_tests_own(self):
        self.assertEqual(self.found(OWN), [(3, "Own")])
        for source in ("impl mitcad_model::kernel::Kernel for Own {}", "impl<K: Kernel> Kernel for Own<K> {}",
                       "impl Kernel\n    for Own\n{}", "impl Kernel for tests::Own {}"):
            with self.subTest(source=source):
                self.assertEqual(self.found(source), [(1, "Own")])

    def test_what_is_no_kernel(self):
        for source in ("impl Own { fn kernel(&self) -> &MockKernel { &self.0 } }",
                       "impl<K: Kernel> DocumentApi<K> for Document<K> {}", "impl ImportKernel for Own {}",
                       "// impl Kernel for Own {}\n", "/* impl Kernel for\n Own {} */", 'f("impl Kernel for Own {}");',
                       'f(r#"an "impl Kernel for Own {}""#);', "fn f<K: Kernel>(kernel: &K) { for a in b {} }"):
            with self.subTest(source=source):
                self.assertEqual(self.found(source), [])
        # A quote as a character does not hide what follows it.
        self.assertEqual(self.found("fn f() { g('\"'); }\n" + OWN), [(4, "Own")])

    def test_where_kernels_are_made(self):
        for name in ("core/ffi-kernel/src/kernel/mod.rs", "core/model-testkit/src/lib.rs", "app/x.rs", "tools/x/src/lib.rs"):
            with self.subTest(name=name):
                self.assertEqual(self.found(OWN, name), [])
        self.assertEqual(self.found(OWN, "core/ffi-other/src/lib.rs"), [(3, "Own")])

    def test_the_listed_places(self):
        faces = OWN.replace("Own", "Faces")
        self.assertEqual(self.found(faces, LISTED), [])
        # Another kernel in a listed file, and a listed one elsewhere.
        self.assertEqual(self.found(faces + "impl Kernel for Own {}\n", LISTED), [(6, "Own")])
        self.assertEqual(self.found(faces), [(3, "Faces")])
        # An entry whose kernel is gone.
        self.write({LISTED: "fn f() {}\n"})
        status, lines = self.check(CHECK, "--files", LISTED)
        self.assertEqual(status, 1, lines)
        self.assertIn("take it out of LISTED", self.findings(lines)[0])

    def test_what_a_branch_changed(self):
        self.base({"core/a/src/lib.rs": OWN, SOURCE: "fn f() {}\n"})
        self.commit({SOURCE: "fn g() {}\n"})
        self.assertEqual(self.check(CHECK, "--base", "base")[0], 0)
        self.commit({SOURCE: OWN})
        status, lines = self.check(CHECK, "--base", "base")
        self.assertEqual((status, [line.split(":")[0] for line in self.findings(lines)]), (1, [SOURCE]), lines)
        self.assertEqual(len(self.findings(self.check(CHECK, "--all")[1])), 2)

    def test_this_repository(self):
        status, lines = self.check(CHECK, "--all", root=lctest.REPO)
        self.assertEqual(status, 0, "\n".join(lines))


if __name__ == "__main__":
    lctest.main()
