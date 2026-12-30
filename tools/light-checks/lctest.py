# SPDX-License-Identifier: MIT
"""What the light checks' tests share (mitcad#5410): a fixture tree of
files in a fresh folder, as a git repository with a base commit when a test
needs the branch's changes, and a check run on it.

The folders go to the folder the test runner made for this test alone
(TMPDIR, `mitcad-test-...`: on the machine the test runs on), else under
$LIGHT_CHECKS_WORK (the ctests set it to a folder of the build), else to the
system's temporary folder, and are removed after each test."""

import contextlib
import importlib.util
import io
import os
import re
import shutil
import subprocess
import sys
import tempfile
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
# The tests read no index that other runs keep, and keep none.
os.environ["MITCAD_LIGHT_CACHE"] = "none"
REPO = os.path.dirname(os.path.dirname(HERE))
sys.path.insert(0, HERE)

import lclib  # noqa: E402

LOADED = {}


# The fixtures' repositories live for one test: git need not wait until they
# are on the disk, nor look after each commit whether to tidy them.
GIT_CONFIG = "[core]\n\tfsync = none\n[gc]\n\tauto = 0\n[maintenance]\n\tauto = false\n"


def git_env(home):
    """The environment of a fixture's git: nobody's settings, and no
    maintenance process after each commit (mitcad#7519)."""
    env = dict(os.environ)
    for name in list(env):
        if name.startswith("GIT_"):
            del env[name]
    env.update(HOME=home, GIT_CONFIG_NOSYSTEM="1", GIT_AUTHOR_NAME="Fixture", GIT_COMMITTER_NAME="Fixture",
               GIT_AUTHOR_EMAIL="fixture@example.invalid", GIT_COMMITTER_EMAIL="fixture@example.invalid",
               GIT_CONFIG_COUNT="1", GIT_CONFIG_KEY_0="maintenance.auto", GIT_CONFIG_VALUE_0="false")
    return env


def work_folder():
    """Where the fixture folders go (None: the system's temporary folder).
    A check node has the build folder over the network: with a repository
    there for each case, repo.light-checks-rust-slips waited 35 to 130 s for
    10 s of processor time, the longer the busier the file system was
    (mitcad#7518, mitcad#7523); the runner's folder for the test
    (tools/testrun/README.md, "Temporary folders") is on the node itself."""
    own = os.environ.get("TMPDIR", "")
    if os.path.basename(own.rstrip("/")).startswith("mitcad-test-") and os.path.isdir(own):
        return os.path.abspath(own)
    work = os.environ.get("LIGHT_CHECKS_WORK")
    if work:
        os.makedirs(work, exist_ok=True)
    return work or None


def loaded(script):
    """A check's script as a module of this process, read and compiled once."""
    if script not in LOADED:
        spec = importlib.util.spec_from_file_location(re.sub(r"\W", "_", script[:-3]), os.path.join(HERE, script))
        module = importlib.util.module_from_spec(spec)
        spec.loader.exec_module(module)
        LOADED[script] = module
    return LOADED[script]


class Case(unittest.TestCase):
    """A test case with a fixture folder of its own (`self.root`)."""

    def setUp(self):
        self.folder = tempfile.mkdtemp(prefix="light-checks-", dir=work_folder())
        self.root = os.path.join(self.folder, "tree")
        self.home = os.path.join(self.folder, "home")
        os.makedirs(self.root)
        os.makedirs(self.home)
        with open(os.path.join(self.home, ".gitconfig"), "w", encoding="utf-8", newline="\n") as handle:
            handle.write(GIT_CONFIG)

    def tearDown(self):
        shutil.rmtree(self.folder, ignore_errors=True)

    def write(self, files):
        """Writes {relative path: text} into the tree."""
        for name, text in files.items():
            path = os.path.join(self.root, name)
            os.makedirs(os.path.dirname(path), exist_ok=True)
            with open(path, "w", encoding="utf-8", newline="\n") as handle:
                handle.write(text)

    def git(self, *args):
        result = subprocess.run(["git", "-C", self.root, *args], capture_output=True, text=True,
                                env=git_env(self.home))
        self.assertEqual(result.returncode, 0, result.stderr)
        return result.stdout

    def base(self, files):
        """The files as the base commit of a repository, its branch `base`
        (what --base names) and a branch `work` checked out from it. Without
        git's template, 16 files of samples a repository (mitcad#7519)."""
        self.write(files)
        self.git("init", "-q", "--template=", "-b", "base")
        self.git("add", "-A")
        self.git("-c", "commit.gpgsign=false", "commit", "-q", "-m", "base")
        self.git("checkout", "-q", "-b", "work")

    def commit(self, files, message="change"):
        self.write(files)
        self.git("add", "-A")
        self.git("-c", "commit.gpgsign=false", "commit", "-q", "-m", message)

    def check(self, script, *args, root=None):
        """Runs a check on the tree: (exit status, its output's lines)."""
        command = [sys.executable, "-I", os.path.join(HERE, script), root or self.root, *args]
        env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
        result = subprocess.run(command, capture_output=True, text=True, env=env)
        return result.returncode, (result.stdout + result.stderr).splitlines()

    def check_here(self, script, *args):
        """check() in this process, for a test with many small trees: a
        process for each reads and compiles the script and its expressions
        again, from the network on a check node (mitcad#7625). One case of
        the test uses check(), as the check is run."""
        module = loaded(script)
        output, status, own = io.StringIO(), None, sys.argv
        sys.argv = [script, self.root, *args]
        try:
            with contextlib.redirect_stdout(output), contextlib.redirect_stderr(output):
                lclib.run(module.CHECK, module.main)
        except SystemExit as ended:
            status = ended.code
        finally:
            sys.argv = own
        return status, output.getvalue().splitlines()

    def findings(self, lines):
        """The finding lines (`file:line: ...`) of a check's output."""
        return [line for line in lines if re.match(r"[^\s:]+:\d+(:\d+)?: ", line)]


def main():
    unittest.main(verbosity=2)
