# SPDX-License-Identifier: MIT
"""The small cabinet of the assembly instructions' tests on the real kernel
(mitcad#7285; assembly-instructions-test.py and
assembly-instructions-look-test.py), all of it synthetic: two sides of one
component, a shelf, a back and a top held by four ISO 4762 screws of the
parts library, which its generator (tools/libraries) makes in the test's
folder; nothing goes over the network. Its explode view Explode1 takes it
apart in the order the screws, the top, the back, the shelf and the second
side, so its instructions have five steps, the screws' last.
"""

import json
import os
import re
import shutil
import stat
import subprocess
import sys

import test_time_scale

STEPS = ["Second side", "Shelf", "Back", "Top", "Fasten the top"]


def fail(message):
    sys.exit(f"FAIL: {message}")


def check(condition, message):
    if not condition:
        fail(message)
    print(f"ok   {message}")


def writable_again(func, path, _error):
    """Clears the read-only flag git gives its object files and retries: on
    Windows a read-only file cannot be removed."""
    os.chmod(path, stat.S_IWRITE | stat.S_IREAD)
    func(path)


def empty_folder(folder):
    """The last run's goes: a library's version is tagged once."""
    if os.path.isdir(folder):
        if sys.version_info >= (3, 12):
            shutil.rmtree(folder, onexc=writable_again)
        else:
            shutil.rmtree(folder, onerror=writable_again)
    os.makedirs(folder)


def board(name, at, size, color):
    """A component of one box, at its place in its own display color."""
    return [
        {"cmd": "create_component", "name": name, "transform": {"translation": at}},
        {"cmd": "add_feature", "def": {"type": "box", "plane": {"type": "origin", "plane": "xy"},
                                       "corner": [0, 0], "length": size[0], "width": size[1], "height": size[2],
                                       "operation": "new_body"}},
        {"cmd": "activate_component", "component": "C0"},
        {"cmd": "set_component_color", "component": name, "color": color},
    ]


def cabinet(library):
    screws = [[9, 60, 718], [9, 240, 718], [591, 60, 718], [591, 240, 718]]
    return [
        *board("Side", [0, 0, 0], [18, 300, 700], 0),
        {"cmd": "copy_occurrence", "occurrence": "Side:1", "transform": {"translation": [582, 0, 0]}},
        *board("Shelf", [18, 0, 341], [564, 290, 18], 1),
        *board("Back", [18, 290, 0], [564, 10, 700], 2),
        *board("Top", [0, 0, 700], [600, 300, 18], 3),
        {"cmd": "insert_component", "name": "Screw", "transform": {"translation": screws[0]},
         "library": {"id": "mitcad-parts", "url": library, "rev": "v1.0.0", "component": "iso4762",
                     "config": "M5x20"}},
        *[{"cmd": "copy_occurrence", "occurrence": "Screw:1", "transform": {"translation": at}} for at in screws[1:]],
        {"cmd": "add_explode_view", "name": "Explode1", "steps": [
            {"name": STEPS[4], "occurrences": [f"Screw:{n}" for n in range(1, 5)], "distance": 120, "direction": "z",
             "note": "Tighten every screw by hand first, then all of them."},
            {"name": STEPS[3], "occurrences": ["Top:1"], "distance": 250, "direction": "z"},
            {"name": STEPS[2], "occurrences": ["Back:1"], "distance": 300, "direction": "y"},
            {"name": STEPS[1], "occurrences": ["Shelf:1"], "distance": 400, "direction": "-y"},
            {"name": STEPS[0], "occurrences": ["Side:2"], "distance": 300, "direction": "x"}]},
    ]


class Work:
    """The test's folder, with the library made and fetched into a cache of
    the test's own."""

    def __init__(self, cli, generator, folder):
        self.cli = os.path.abspath(cli)
        self.folder = os.path.abspath(folder)
        empty_folder(self.folder)
        config = self.path("gitconfig")
        with open(config, "w", encoding="utf-8"):
            pass
        self.environment = dict(os.environ, MITCAD_LIBRARIES_DIR=self.path("cache"), GIT_CONFIG_NOSYSTEM="1",
                                GIT_CONFIG_GLOBAL=config, PYTHONDONTWRITEBYTECODE="1")
        library = self.path("mitcad-parts")
        self.execute("the screws' library made",
                     [sys.executable, os.path.abspath(generator), "--cli", self.cli, "--out", library, "--sizes", "M5",
                      "--standards", "iso4762", "--version", "1.0.0", "--commit", "--no-render"])
        self.execute("the library fetched", [self.cli, "library", "fetch", library])
        self.library = library.replace(os.sep, "/")

    def path(self, name):
        return os.path.join(self.folder, name)

    def execute(self, name, command):
        done = subprocess.run(command, cwd=self.folder, env=self.environment, capture_output=True, text=True,
                              timeout=test_time_scale.limit(60), check=False)
        if done.returncode != 0:
            fail(f"{name} ({done.returncode}):\n{done.stdout[-3000:]}{done.stderr[-3000:]}")
        print(f"ok   {name}")
        return done.stdout

    def run(self, name, steps, opened=None):
        """Runs a script and saves its design as <name>.mitcad."""
        script = self.path(f"{name}.json")
        with open(script, "w", encoding="utf-8") as f:
            json.dump(steps, f, indent=1)
        design = self.path(f"{name}.mitcad")
        command = [self.cli, "run", script, "--save", design]
        if opened:
            command += ["--open", opened]
        return design, self.execute(name, command)

    def pdf(self, design, drawing, name):
        """A drawing as a PDF file, with the number of its pages."""
        out = self.path(name)
        self.execute(name, [self.cli, "export-drawing", design, out, "--drawing", drawing])
        with open(out, "rb") as f:
            data = f.read()
        return out, len(re.findall(rb"/Type\s*/Page(?![a-zA-Z])", data))
