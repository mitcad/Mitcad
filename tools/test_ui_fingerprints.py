#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""The UI tests' fingerprints made in one pass (tools/ui-fingerprints.py)
against the check script's own, a test at a time (`ui_fingerprint`, cut out of
tools/check-all.sh with what it calls): the same bytes on a small tree with
each case that decides them, and again after a change of one file of each kind;
and what the plan does with the helper's answer (`ui_fingerprints_all`).

    python3 -I tools/test_ui_fingerprints.py        (the ctest repo.ui-fingerprints)

The scratch trees go to the folder the test runner made for this test alone
(TMPDIR, `mitcad-test-...`: on the machine it runs on, removed after it).
Without that runner they go to $UI_FINGERPRINTS_WORK (default
build/ui-fingerprints-self-test in the checkout), one per test, overwritten by
each run and never removed. With UI_FINGERPRINTS_TREE=<a checkout> a test more
compares UI_FINGERPRINTS_COUNT (20) of that checkout's UI tests.
"""

import os
import re
import subprocess
import sys
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
CHECK = os.path.join(HERE, "check-all.sh")


def work_folder():
    """Where the scratch trees go. The build folder is on a network file system
    for a check node, where the thousands of small files that find, sort and
    md5sum read here took up to three times the test's own processor time
    (mitcad#7336); the runner's folder is on the node itself."""
    own = os.environ.get("TMPDIR", "")
    if os.path.basename(own.rstrip("/")).startswith("mitcad-test-") and os.path.isdir(own):
        return os.path.join(os.path.abspath(own), "ui-fingerprints")
    return os.path.abspath(os.environ.get("UI_FINGERPRINTS_WORK")
                           or os.path.join(HERE, "..", "build", "ui-fingerprints-self-test"))


WORK = work_folder()

# In a check this test runs with what the check exports: its settings (the
# pending rows' MITCAD_TEST_CATEGORIES_FILE among them) are not the test's.
for _name in [n for n in os.environ if n.startswith("MITCAD_")]:
    del os.environ[_name]

FUNCTIONS = ("now_us", "seconds_since", "files_digest", "ui_declared", "ui_smoke", "ui_test_deps",
             "ui_fingerprint", "ui_fingerprints_all")

# The script's own variables, its digests given.
PRELUDE = r"""
set -uo pipefail
cd "$1" || exit 2
source "$REPO/tools/check-step-order.sh"
LOGS=$OUT TIME_SCALE=1
UI_COMMON=(app geometry core) UI_SMOKE=(smoke workflow command file)
UI_LIBRARY=(tools/ui-test-lib.sh tools/ui-image-stats.py tools/xwd2png.py tools/ui-visible-text-allow.txt)
UI_DRIVER=app/framework/TestDriver.cpp
UI_DRIVER_ALL=(app/framework/TestDriver.cpp app/framework/TestDriver.hpp app/framework/TestDriver?*.cpp)
UI_BASE_FINGERPRINT=ba5e UI_COMMON_FINGERPRINT="" UI_LAYOUT_FINGERPRINT=1a40 UI_OCCT_FINGERPRINT=0cc7
UI_CLI_FINGERPRINT=c11
ui_wanted() { return 0; }
"""

# Both ways for every test, four of the loop's at a time, the next as soon as
# one has ended: "name one-pass loop". The plan's own comparison is of COMPARED
# tests: one where this compares every test itself, as each of the loop's
# starts some 7 programs, and with the plan's 20 every one was made twice
# (mitcad#7336).
BOTH = r"""
UI_FINGERPRINTS_COMPARED=${COMPARED:-1}
ui_fingerprints_all
echo "said $UI_ONE_PASS_SAID"
both() {
  echo "$1 ${UI_ONE_PASS[$1]:-none} $(ui_fingerprint "$1" "$UI_BASE_FINGERPRINT" "$UI_COMMON_FINGERPRINT" \
    "$UI_LAYOUT_FINGERPRINT")"
}
started=0
for test in tools/ui-*-test.sh; do
  name=${test#tools/ui-}
  name=${name%-test.sh}
  case $name in macos*) continue ;; esac
  both "$name" &
  started=$((started + 1))
  [ "$started" -lt 4 ] || wait -n
done
wait
"""

PATCH = "%s\n\ndiff --git a/src/F.cxx b/src/F.cxx\n--- a/src/F.cxx\n+++ b/src/F.cxx\n@@ -1 +1 @@\n-a\n+%s\n"

# What each test of the small tree declares: the cases that decide the bytes.
DECLARES = {
    "plain": "app/sketch",
    "slash": "app/sketch/ app/sketch//",
    "twice": "app/sketch app app/sketch/sketch.cpp",
    "missing": "app/no-such-folder app/sketch/no-such.cpp app/sketch/sketch.cpp/",
    "links": "app/links app/links/folder app/links/file app/links/folder/",
    "documents": "docs app/sketch/README.md",
    "caches": "app/__pycache__ app/cached",
    "patches": "third_party",
    "sketch": "core/sketch/solver",
    "sketch-like": "core/sketching",
    "geometry": "geometry/src",
    "geometry-like": "geometry2",
    "cli": "tools/cli app/sketch tools/cli",
    "driver": "app/framework/TestDriver.cpp app/sketch",
    "driver-parts": "app/framework/TestDriverViews.cpp app/framework",
    "order": "app/order",
    "dots": "./app/sketch app/../app/sketch",
    "smoke": "app/sketch",
    "file": "geometry tools/cli app/framework/TestDriver.cpp",
    "nothing": None,
}


def functions(text, names):
    """The named functions of the check script, as it has them, with the
    variables set right above them, and the ui_* functions they call that
    PRELUDE has no stand-in for."""
    out = ["declare -A UI_LIBRARY_DIGEST UI_DRIVER_FILES UI_ONE_PASS",
           "UI_TEST_DEPS_READ=0 UI_ONE_PASS_SAID='' UI_ONE_PASS_ASKED=0"]
    out.append(re.search(r"^UI_FINGERPRINTS_COMPARED=\d+$", text, re.M).group(0))
    todo, seen = list(names), set(names) | set(re.findall(r"^(\w+)\(\)", PRELUDE, re.M))
    for name in todo:
        m = re.search(r"^%s\(\) \{(?:.*\}$|.*\n(?:.*\n)*?\}$)" % re.escape(name), text, re.M)
        if not m:
            raise AssertionError("the check script has no function " + name)
        out.append(m.group(0))
        for called in re.findall(r"\bui_[a-z_]+\b", m.group(0)):
            if called not in seen and re.search(r"^%s\(\) \{" % called, text, re.M):
                seen.add(called)
                todo.append(called)
    return "\n".join(out) + "\n"


def script_runs_here():
    """The check script's own needs: bash 4 and GNU's md5sum, sort -z, grep -z.
    Each has to hold: after an unknown option (declare -A in macOS's bash 3.2)
    bash goes on with the next command."""
    try:
        return subprocess.run(["bash", "-c", "declare -A m=([a]=1) && command -v md5sum timeout > /dev/null && "
                               "printf 'b\\0a\\0' | sort -z | grep -zq a"], capture_output=True).returncode == 0
    except OSError:
        return False


@unittest.skipIf(os.name == "nt", "the check script runs off Windows")
@unittest.skipUnless(script_runs_here(), "the check script needs bash 4 and GNU tools; "
                     "macOS is checked with tools/test-macos.sh")
class UiFingerprints(unittest.TestCase):
    """In the C locale, where every sort orders any two names: in another one
    the sort of a cluster node (uutils 0.8) takes names that differ only in
    punctuation as equal and leaves them as they came in."""

    def setUp(self):
        self.root = os.path.join(WORK, self.id().rsplit(".", 1)[-1])
        self.tree = os.path.join(self.root, "tree")
        self.out = os.path.join(self.root, "out")
        os.makedirs(self.out, exist_ok=True)

    def write(self, name, text):
        path = os.path.join(self.tree, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        with open(path, "wb") as f:
            f.write(text if isinstance(text, bytes) else text.encode())

    def link(self, target, name):
        path = os.path.join(self.tree, name)
        os.makedirs(os.path.dirname(path), exist_ok=True)
        if not os.path.islink(path):
            os.symlink(target, path)

    def move(self, name, to):
        os.replace(os.path.join(self.tree, name), os.path.join(self.tree, to))

    def small_tree(self, deps=True):
        for name, text in {
                "app/sketch/sketch.cpp": "int a;\n", "app/sketch/part.hpp": "", "app/sketch/README.md": "# A\n",
                "app/sketch/deep/er/x.cpp": "no line end", "app/sketch/.hidden": "h\n", "app/sketch/notes.md.txt": "n\n",
                "app/__pycache__/a.pyc": "c1\n", "app/cached/b.py": "b\n", "app/cached/__pycache__/b.pyc": "c2\n",
                "app/cached/not__pycache__/c.py": "c\n",
                "app/framework/TestDriver.cpp": "driver\n", "app/framework/TestDriver.hpp": "header\n",
                "app/framework/TestDriverViews.cpp": "views\n", "app/framework/TestDriverMouse.cpp": "mouse\n",
                "docs/a.md": "# D\n", "docs/b.txt": "b\n",
                "core/sketch/solver/s.rs": "s\n", "core/sketching/t.rs": "t\n", "core/geom2d/g.rs": "g\n",
                "geometry/src/f.cpp": "f\n", "geometry2/g.cpp": "g\n",
                "third_party/ports/0001-a.patch": PATCH % ("Rounds an edge.", "b"),
                "third_party/ports/0002-no-diff.patch": "Only words.\n",
                "third_party/ports/0003-body.patch": "Index: x\nbody", "third_party/ports/portfile.cmake": "p\n",
                "tools/ui-test-lib.sh": "lib() { :; }\n", "tools/ui-image-stats.py": "stats\n", "tools/xwd2png.py": "png\n",
                "tools/ui-visible-text-allow.txt": "allow\n", "tools/cli/main.cpp": "cli\n",
                "tools/ui-macos-x-test.sh": "# check-all sources: app\n"}.items():
            self.write(name, text)
        # Names whose order depends on the locale.
        for name in ("a-b", "a_b", "aB", "Ab", "ab", "a b", "a.b", "a-B", "B", "b", "10", "9", "a/z", "a-c/z"):
            self.write("app/order/%s.txt" % name, name + "\n")
        # The file a later step adds waits outside the declared folders (an
        # earlier run left it where that step puts it).
        os.makedirs(os.path.join(self.tree, "spare"), exist_ok=True)
        if os.path.exists(os.path.join(self.tree, "app/sketch/new.cpp")):
            self.move("app/sketch/new.cpp", "spare/new.cpp")
        self.write("spare/new.cpp", "new\n")
        self.link("../sketch", "app/links/folder")
        self.link("../sketch/sketch.cpp", "app/links/file")
        self.link("nowhere", "app/links/broken")
        self.write("app/links/real.cpp", "r\n")
        for name, sources in DECLARES.items():
            text = "#!/bin/bash\n# SPDX-License-Identifier: MIT\n"
            if sources:
                # Over several lines, with more blanks than one, and a line that
                # is none; two of the tests end with one without a line break.
                half = sources.split(" ")
                text += "".join("# check-all sources:  %s\n" % part for part in half[:-1])
                text += " # check-all sources: app\necho %s\n# check-all sources: %s" % (name, half[-1])
                text += "" if name in ("twice", "sketch-like") else "\n"
            self.write("tools/ui-%s-test.sh" % name, text)
        # A stand-in for tools/ui-test-deps.py: no digest for two of the tests.
        table = "".join("%s\t%032x\tapp/framework/TestDriver.cpp app/framework/TestDriverMouse.cpp\n" % (name, i + 1)
                        for i, name in enumerate(sorted(DECLARES)) if name not in ("plain", "driver-parts"))
        self.write("tools/ui-test-deps.py", "import sys\nsys.stdout.write(%r)\nsys.exit(%d)\n" % (table, 0 if deps else 1))

    def run_both(self, tree=None, body=BOTH, **env):
        with open(CHECK, encoding="utf-8") as f:
            script = PRELUDE + functions(f.read(), FUNCTIONS) + "ui_test_deps\n" + body
        path = os.path.join(self.out, "both.sh")
        with open(path, "w", encoding="utf-8") as f:
            f.write(script)
        done = subprocess.run(["bash", path, tree or self.tree], capture_output=True, text=True, timeout=300,
                              env={**os.environ, "REPO": os.path.dirname(HERE), "PIPE": os.path.dirname(HERE),
                                   "OUT": self.out, "LC_ALL": "C", **env})
        self.assertEqual(done.stderr, "")
        said, rows = "", {}
        for line in done.stdout.splitlines():
            if line.startswith("said "):
                said = line[5:]
            elif line.startswith("== "):
                continue
            else:
                name, one, loop = line.split(" ")
                rows[name] = (one, loop)
        return said, rows

    def same(self, compared=1, **env):
        """Every test's fingerprint, once both ways gave the same."""
        said, rows = self.run_both(COMPARED=str(compared), **env)
        self.assertEqual(sorted(rows), sorted(DECLARES))
        self.assertEqual({n for n, (one, loop) in rows.items() if one != loop}, set(), said)
        self.assertRegex(said, r"^in [\d.]+ s \(%d compared with the loop's in [\d.]+ s, the same\)$" % compared)
        return {n: one for n, (one, _) in rows.items()}

    def test_the_same_bytes_and_a_change_of_each_kind(self):
        self.small_tree()
        # (The plan's own comparison of 20 too.)
        before = self.same(compared=20)
        self.assertEqual(len(set(before.values())), len(before), "each test has its own")
        everyone = set(DECLARES)
        app = {"plain", "slash", "twice", "links", "cli", "driver", "dots", "smoke"}
        for name, text, moved in (
                ("app/sketch/sketch.cpp", "int b;\n", app),
                ("app/sketch/new.cpp", None, app),
                ("app/sketch/README.md", "# B\n", set()),
                ("docs/a.md", "# E\n", set()),
                ("app/cached/__pycache__/b.pyc", "c3\n", set()),
                ("third_party/ports/0001-a.patch", PATCH % ("Rounds an edge and its corner.", "b"), set()),
                ("third_party/ports/0001-a.patch", PATCH % ("Rounds an edge and its corner.", "c"), {"patches"}),
                # Not sketch-like: its last path and core/geom2d are one word.
                ("core/geom2d/g.rs", "g2\n", {"sketch"}),
                ("geometry/src/f.cpp", "f2\n", {"geometry", "file"}),
                ("app/framework/TestDriverMouse.cpp", "mouse 2\n", {"driver", "driver-parts", "file", "twice"}),
                ("app/framework/TestDriverViews.cpp", "views 2\n", {"driver-parts", "twice"}),
                ("tools/ui-test-lib.sh", "lib() { true; }\n", {"plain", "driver-parts"}),
                ("tools/ui-order-test.sh", "# check-all sources: app/order\necho 2\n", {"order"}),
                ("app/order/a_b.txt", "2\n", {"order", "twice"})):
            # The smoke set's digest of the application moves with app/, core/ and geometry/.
            if name.startswith(("app/", "core/", "geometry/")) and not name.endswith((".md", ".pyc")):
                moved = moved | {"smoke", "file"}
            with self.subTest(changed=name, text=text):
                if text is None:
                    self.move("spare/new.cpp", name)
                else:
                    self.write(name, text)
                after = self.same()
                self.assertEqual({n for n in everyone if after[n] != before[n]}, moved)
                before = after

    def names_tie(self, locale):
        """The system's sort leaves some of the small tree's names in the order
        they came in, in this locale."""
        names = []
        for at, _, files in os.walk(os.path.join(self.tree, "app")):
            names += [os.path.join(os.path.relpath(at, self.tree), name) for name in files]
        names += [name.replace("app/sketch/", "app/sketch//") for name in names if name.startswith("app/sketch/")]
        one, other = (subprocess.run(["sort", "-z"], input="".join(name + "\0" for name in given).encode(),
                                     stdout=subprocess.PIPE, check=True, env={**os.environ, "LC_ALL": locale}).stdout
                      for given in (names, names[::-1]))
        return one != other

    def same_or_not_used(self, **env):
        """Where names tie, the two ways may differ: then nothing of the one
        pass is used, and only tests with such names are the reason."""
        said, rows = self.run_both(COMPARED="20", **env)
        self.assertEqual(sorted(rows), sorted(DECLARES))
        if "none used" in said:
            self.assertRegex(said, r"another fingerprint than the loop's for ui-(order|slash|twice)"
                                   r"( ui-(order|slash|twice))*\)$")
            self.assertEqual({one for one, _ in rows.values()}, {"none"})
        else:
            self.assertEqual({n for n, (one, loop) in rows.items() if one != loop}, set(), said)

    def test_names_that_the_sort_takes_as_equal(self):
        self.small_tree()
        folder = os.path.join(self.root, "bin")
        os.makedirs(folder, exist_ok=True)
        with open(os.path.join(folder, "sort.py"), "w", encoding="utf-8") as f:
            f.write("import re, sys\n"
                    "assert sys.argv[1:] == ['-z'], sys.argv\n"
                    "names = sys.stdin.buffer.read().split(b'\\0')[:-1]\n"
                    "names.sort(key=lambda name: re.sub(rb'[^0-9a-z]', b'', name.lower()))\n"
                    "sys.stdout.buffer.write(b''.join(name + b'\\0' for name in names))\n")
        with open(os.path.join(folder, "sort"), "w", encoding="utf-8") as f:
            f.write("#!/bin/sh\nexec '%s' -I '%s' \"$@\"\n" % (sys.executable, os.path.join(folder, "sort.py")))
        os.chmod(os.path.join(folder, "sort"), 0o755)
        self.same_or_not_used(PATH=folder + os.pathsep + os.environ["PATH"])

    def test_in_another_locale(self):
        self.small_tree()
        with_c = self.same()
        listed = subprocess.run(["locale", "-a"], capture_output=True, text=True).stdout.split()
        other = next((x for x in listed if re.fullmatch(r"en_US\.utf-?8", x, re.I)), None)
        if other and self.names_tie(other):
            self.same_or_not_used(LC_ALL=other)
        elif other:
            self.assertNotEqual(self.same(LC_ALL=other)["order"], with_c["order"],
                                "the order of the files is the locale's")

    def test_without_the_deps_table(self):
        self.small_tree(deps=False)
        self.same()

    def test_a_docked_runs_twin(self):
        """A test that runs another's Docked passes depends on what that one
        declares and on its script (`ui_docked_base`)."""
        with open(CHECK, encoding="utf-8") as f:
            if "\nui_docked_base() {" not in f.read():
                self.skipTest("the check script has no Docked twins")
        self.small_tree()
        twins = {"plain-docked": "plain", "sketch-like-docked": "sketch-like", "geometry-docked": "geometry",
                 "cli-docked": "cli", "driver-docked": "driver"}
        for name, base in twins.items():
            self.write("tools/ui-%s-test.sh" % name, "#!/bin/bash\n# check-all docked pass of: %s\n" % base)

        def both():
            said, rows = self.run_both()
            self.assertEqual({n for n, (one, loop) in rows.items() if one != loop}, set(), said)
            self.assertIn("the same", said)
            return {n: one for n, (one, _) in rows.items()}
        before = both()
        self.assertEqual(sorted(before), sorted([*DECLARES, *twins]))
        for name, text, moved in (("geometry/src/f.cpp", "f3\n", {"geometry", "geometry-docked"}),
                                  ("tools/ui-cli-test.sh", "# check-all sources: tools/cli\n", {"cli", "cli-docked"})):
            self.write(name, text)
            after = both()
            self.assertEqual({n for n in after if after[n] != before[n]} - {"smoke", "file"}, moved)
            before = after

    def test_an_odd_file_name_is_left_to_the_loop(self):
        self.small_tree()
        self.write("odd/\u00e4.txt", "a\n")
        self.write("tools/ui-odd-test.sh", "# check-all sources: odd\n")
        said, rows = self.run_both()
        self.assertEqual(rows["odd"][0], "none")
        self.assertRegex(rows["odd"][1], "^[0-9a-f]{32}$")
        self.assertEqual({n for n, (one, loop) in rows.items() if one != loop}, {"odd"})
        self.assertIn("the same", said)

    def helper(self, text):
        """A checkout whose helper is this text, for the pipeline's folder."""
        pipe = os.path.join(self.root, "pipe")
        os.makedirs(os.path.join(pipe, "tools"), exist_ok=True)
        with open(os.path.join(pipe, "tools", "ui-fingerprints.py"), "w", encoding="utf-8") as f:
            f.write(text)
        return pipe

    def test_a_helper_that_fails_hangs_or_differs_is_not_used(self):
        self.small_tree()
        some = "for name in ('plain', 'cli'): print(name + '\\t' + 32 * '0')\n"
        for text, said, body in (
                ("print('plain\\t' + 32 * '0')\nraise SystemExit(3)\n", r"failed with status 3", BOTH),
                (some + "import sys, time\nsys.stdout.flush()\ntime.sleep(30)\n", r"failed with status 124",
                 "timeout() { command timeout -k 1 1 \"${@:4}\"; }\n" + BOTH),
                ("pass\n", r"it made none", BOTH),
                (some, r"none used: another fingerprint than the loop's for ui-(plain ui-cli|cli ui-plain)\)$", BOTH)):
            with self.subTest(said=said):
                got, rows = self.run_both(body=body, PIPE=self.helper(text), COMPARED="20")
                self.assertRegex(got, said)
                self.assertEqual({one for one, _ in rows.values()}, {"none"})

    def test_a_named_test_alone(self):
        """With --only one UI test: its fingerprint alone, and no digest of the
        application's sources when no smoke test is wanted."""
        self.small_tree()
        body = ("ui_wanted() { [ \"$1\" = cli ]; }\nui_fingerprints_all\n"
                "echo \"said ${!UI_ONE_PASS[*]} common ${UI_COMMON_FINGERPRINT:-none}: $UI_ONE_PASS_SAID\"\n")
        said, _ = self.run_both(body=body)
        self.assertRegex(said, r"^cli common none: in [\d.]+ s \(1 compared with")

    def test_the_plan_looks_them_up(self):
        with open(CHECK, encoding="utf-8") as f:
            text = f.read()
        plan = functions(text, ["ui_plan"])
        for want in ('[ "$UI_ONE_PASS_ASKED" = 1 ] || ui_fingerprints_all', 'if [ -n "${UI_ONE_PASS[$name]:-}" ]; then',
                     'UI_FINGERPRINTS[$name]=$(ui_fingerprint "$name"', "== ui: fingerprints: $one_pass from"):
            self.assertIn(want, plan)
        self.assertLess(plan.index("ui_layout_fingerprint"), plan.index("ui_fingerprints_all"))

    @unittest.skipUnless(os.environ.get("UI_FINGERPRINTS_TREE"), "UI_FINGERPRINTS_TREE names no checkout")
    def test_a_checkout(self):
        body = ("UI_FINGERPRINTS_COMPARED=%d\nui_fingerprints_all\n"
                "echo \"said ${#UI_ONE_PASS[@]} tests $UI_ONE_PASS_SAID\"\n"
                % int(os.environ.get("UI_FINGERPRINTS_COUNT", "20")))
        said, _ = self.run_both(tree=os.path.abspath(os.environ["UI_FINGERPRINTS_TREE"]), body=body)
        print(said)
        self.assertRegex(said, r"the same\)$")


if __name__ == "__main__":
    unittest.main()
