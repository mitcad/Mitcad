# SPDX-License-Identifier: MIT
"""Export on Save (mitcad#7241) with the real kernel, through `mitcad-cli run`.

A design of two shown bodies and a hidden one writes its STEP, STL and 3MF
files with its save. They hold what the `export` command writes of the saved
design's visible bodies with the same options: the same bytes, but for the
time in a STEP file's header. A save that does not ask for them writes the
design alone, and files that are there already stay unless they are to be
replaced.

    python3 export-on-save-test.py --cli <mitcad-cli> --work <folder>
"""

import argparse
import json
import re
import subprocess
import sys
import tempfile
import zipfile
from pathlib import Path

import test_time_scale

TIMEOUT = test_time_scale.limit(60)

FORMATS = {
    "step": {"schema": "ap242", "unit": "in"},
    "stl": {"refinement": "high", "ascii": False},
    "3mf": {"refinement": "low"},
}


def check(condition, message):
    if not condition:
        sys.exit(f"FAIL: {message}")


def box(corner, size):
    return {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": corner, "length": size,
                                          "width": size, "height": size, "operation": "new_body"}}


def run(cli, script, *options, status=0):
    done = subprocess.run([cli, "run", str(script), *map(str, options)], capture_output=True, text=True,
                          encoding="utf-8", timeout=TIMEOUT)
    check((done.returncode == 0) == (status == 0),
          f"run {options}: exit status {done.returncode}\n{done.stdout}{done.stderr}")
    answers = [line.split(": ", 1)[1] for line in done.stdout.splitlines() if line.startswith("Export on Save: ")]
    return json.loads(answers[0])["files"] if answers else None


def content(path):
    """A file's content without the time it was written."""
    if path.suffix == ".3mf":
        with zipfile.ZipFile(path) as package:
            return {name: package.read(name) for name in sorted(package.namelist())}
    data = path.read_bytes()
    if path.suffix == ".step":
        data, count = re.subn(rb"\d{4}-\d\d-\d\dT\d\d:\d\d:\d\d", b"<time>", data)
        check(count == 1, f"{path.name} names {count} times")
    return data


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--cli", required=True)
    parser.add_argument("--work", required=True)
    given = parser.parse_args()
    Path(given.work).mkdir(parents=True, exist_ok=True)
    with tempfile.TemporaryDirectory(dir=given.work) as temporary:
        work = Path(temporary).resolve()
        saved = work / "saved"
        by_hand = work / "by hand"
        saved.mkdir()
        by_hand.mkdir()
        design = saved / "Bracket.mitcad"
        script = work / "make.json"
        script.write_text(json.dumps([
            box([0, 0], 20), box([40, 0], 10), box([5, 5], 50),
            {"cmd": "set_body_visible", "uid": "F3.b0", "visible": False},
            {"cmd": "set_export_on_save", "formats": FORMATS},
        ]), encoding="utf-8")

        check(run(given.cli, script, "--save", design) is None, "a save that did not ask answered of files")
        check([p.name for p in saved.iterdir()] == ["Bracket.mitcad"], "a save that did not ask wrote files")

        files = run(given.cli, script, "--save", design, "--export-on-save")
        check([(f["format"], f["status"]) for f in files] == [(name, "written") for name in FORMATS],
              f"the files: {files}")
        # The first two boxes; the hidden one's uid is the third feature's.
        check([f["bodies"] for f in files] == [2, 2, 2], f"the bodies: {files}")
        check(sorted(p.name for p in saved.iterdir()) ==
              ["Bracket.3mf", "Bracket.mitcad", "Bracket.step", "Bracket.stl"], "other files are there")

        export = work / "export.json"
        export.write_text(json.dumps([
            {"cmd": "export", "path": str(by_hand / f"Bracket.{name}"), "format": name, "visible": True, **options}
            for name, options in FORMATS.items()]), encoding="utf-8")
        run(given.cli, export, "--open", design)
        for name in FORMATS:
            check(content(saved / f"Bracket.{name}") == content(by_hand / f"Bracket.{name}"),
                  f"the {name} file differs from the one the export command writes")

        # A file that is there already stays, and the run says so.
        stl = saved / "Bracket.stl"
        stl.write_bytes(b"somebody else's")
        files = run(given.cli, script, "--save", design, "--export-on-save", status=1)
        check([f["status"] for f in files] == ["foreign"] * 3, f"files that were there: {files}")
        check(stl.read_bytes() == b"somebody else's", "a file that was there was replaced")
        run(given.cli, script, "--save", design, "--export-on-save", "--replace-exports")
        check(content(stl) == content(by_hand / "Bracket.stl"), "the file was not replaced")
    print("PASS: the files of a save are the export command's")


if __name__ == "__main__":
    main()
