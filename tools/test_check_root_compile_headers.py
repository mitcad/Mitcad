#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Tests of tools/check-root-compile.py's choice of files for changed headers:
what ninja's dependency log says, and the few files that compile each header
once (--header-users one). Nothing is compiled."""

import importlib.util
import os
import subprocess
import unittest
from unittest import mock

HERE = os.path.dirname(os.path.abspath(__file__))
SPEC = importlib.util.spec_from_file_location("check_root_compile", os.path.join(HERE, "check-root-compile.py"))
root_compile = importlib.util.module_from_spec(SPEC)
SPEC.loader.exec_module(root_compile)

SOURCE = os.path.abspath(os.path.join(os.sep, "src"))
BUILD = os.path.join(SOURCE, "build", "dev")
DEPS = """\
a.o: #deps 3, deps mtime 1 (VALID)
    ../../a.cpp
    ../../wide.hpp
    ../../narrow.hpp

b.o: #deps 2, deps mtime 1 (VALID)
    ../../b.cpp
    ../../wide.hpp

moc.o: #deps 1, deps mtime 1 (VALID)
    ../../wide.hpp

c.o: #deps 2, deps mtime 1 (STALE)
    ../../c.cpp
    ../../other.hpp

d.o: #deps 2, deps mtime 1 (VALID)
    ../../d.cpp
    ../../calm.hpp
"""


def path(name):
    return os.path.join(SOURCE, name)


def entry(name):
    return {"directory": BUILD, "file": path(name + ".cpp"), "output": name + ".o"}


class HeaderUsersTest(unittest.TestCase):
    ENTRIES = [entry(name) for name in "abcd"]
    HEADERS = {path("wide.hpp"), path("narrow.hpp"), path("other.hpp")}

    def users(self, headers, status=0):
        done = subprocess.CompletedProcess([], status, DEPS, "")
        with mock.patch.object(root_compile.subprocess, "run", return_value=done):
            return root_compile.header_users(BUILD, headers, self.ENTRIES)

    def chosen(self, headers, sources=()):
        users = self.users(headers)
        return [os.path.basename(e["file"]) for e in root_compile.one_user_each(users, {path(s) for s in sources})]

    def test_the_users_with_their_headers(self):
        self.assertEqual([(e["output"], {os.path.basename(h) for h in named}) for e, named in self.users(self.HEADERS)],
                         [("a.o", {"wide.hpp", "narrow.hpp"}), ("b.o", {"wide.hpp"}), ("c.o", {"other.hpp"})])
        self.assertIsNone(self.users(self.HEADERS, status=1), "no dependency log")

    def test_each_header_once(self):
        self.assertEqual(self.chosen(self.HEADERS), ["a.cpp", "c.cpp"])
        self.assertEqual(self.chosen({path("wide.hpp")}), ["a.cpp"], "the first of equals")
        # A changed source that includes it compiles it already.
        self.assertEqual(self.chosen(self.HEADERS, ["a.cpp"]), ["c.cpp"])
        self.assertEqual(self.chosen(self.HEADERS, ["b.cpp"]), ["a.cpp", "c.cpp"])

    def test_no_user(self):
        self.assertEqual(self.chosen({path("unused.hpp")}), [])
        self.assertEqual(self.chosen(set()), [])


if __name__ == "__main__":
    unittest.main()
