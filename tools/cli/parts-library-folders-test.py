# SPDX-License-Identifier: MIT
"""Only the parts library's own folders of designs kept as command scripts
go into the parts library (mitcad#4435). make-parts-library.py's
design_folders: a folder with a designs.json that PARTS_DESIGN_FOLDERS does
not list is left out, and said so, also the Gridfinity designs of
tools/libraries, which MitCad Cloud's Community library publishes; such a
folder given with --designs is refused, before anything is made. Then a
dry generation of the default version (2.13.0): make-parts-library.py's
main with its generators, the library index and check replaced by stand-ins (the
materials and print profiles copied as in a real run): no folder of
designs is built, its out folder has no gridfinity/ folder, no Gridfinity
design or preview, and its manifest, README.md and SOURCES.md and the
script's version notes name no Gridfinity. Needs only Python.

    python3 parts-library-folders-test.py --libraries <tools/libraries> --work <folder>
"""

import argparse
import importlib.util
import io
import json
import os
import sys
import tempfile

FAILURES = []
VERSION = "2.13.0"


def check(condition, message):
    if not condition:
        FAILURES.append(message)


def load(libraries):
    path = os.path.join(libraries, "make-parts-library.py")
    spec = importlib.util.spec_from_file_location("make_parts_library", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


def captured(function, *arguments):
    """Runs `function` with its standard output kept (a stream that can be
    reconfigured, as the generator's main does) and returns its result,
    the output, and the exit message when it stopped."""
    stream = io.TextIOWrapper(io.BytesIO(), encoding="utf-8", newline="\n")
    saved = sys.stdout
    sys.stdout = stream
    result, stopped = None, None
    try:
        result = function(*arguments)
    except SystemExit as e:
        stopped = str(e.code)
    finally:
        sys.stdout = saved
    stream.flush()
    return result, stream.buffer.getvalue().decode("utf-8"), stopped


def write(path, text):
    os.makedirs(os.path.dirname(path), exist_ok=True)
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


def files_of(folder):
    return sorted(os.path.relpath(os.path.join(root, name), folder).replace(os.sep, "/")
                  for root, _dirs, names in os.walk(folder) for name in names)


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--libraries", required=True, help="tools/libraries")
    parser.add_argument("--work", required=True, help="a folder of the build tree")
    args = parser.parse_args()
    libraries = os.path.abspath(args.libraries)
    work = os.path.abspath(args.work)
    os.makedirs(work, exist_ok=True)
    parts = load(libraries)
    gridfinity = os.path.join(libraries, "gridfinity")

    # The list names the parts library's folders; the Gridfinity folder,
    # which has a designs.json, is not one of them.
    check(os.path.isfile(os.path.join(gridfinity, "designs.json")),
          "tools/libraries/gridfinity has no designs.json: this test no longer covers a folder outside the list")
    check("gridfinity" not in parts.PARTS_DESIGN_FOLDERS,
          f"PARTS_DESIGN_FOLDERS names the Gridfinity designs: {parts.PARTS_DESIGN_FOLDERS}")
    chosen, out, stopped = captured(parts.design_folders, [], libraries)
    check(stopped is None, f"design_folders of tools/libraries stopped: {stopped}")
    check(all(os.path.basename(f) in parts.PARTS_DESIGN_FOLDERS for f in chosen or []),
          f"design_folders of tools/libraries chose a folder the list does not name: {chosen}")
    check(gridfinity not in (chosen or []), "the Gridfinity designs chosen for the parts library")
    check("gridfinity: left out" in out, f"the Gridfinity folder's leaving out is not said:\n{out}")

    with tempfile.TemporaryDirectory(prefix="parts-library-folders-", dir=work) as scratch:
        # A folder of the list and one outside it, both with a designs.json,
        # and a folder without one: only the listed folder is chosen.
        root = os.path.join(scratch, "libraries")
        for name in ("own-designs", "cloud-designs"):
            write(os.path.join(root, name, "designs.json"), '{"components": []}\n')
        os.makedirs(os.path.join(root, "plain"))
        listed = parts.PARTS_DESIGN_FOLDERS
        parts.PARTS_DESIGN_FOLDERS = ("own-designs",)
        try:
            chosen, out, stopped = captured(parts.design_folders, [], root)
            check(chosen == [os.path.join(root, "own-designs")],
                  f"design_folders chose {chosen}, not the listed own-designs alone")
            check("cloud-designs: left out" in out, f"the folder outside the list is not said left out:\n{out}")
            check("plain" not in out, f"a folder without a designs.json is named:\n{out}")
            # --designs: a listed folder is taken, another refused.
            chosen, _out, stopped = captured(parts.design_folders, [os.path.join(root, "own-designs")], root)
            check(stopped is None and chosen == [os.path.join(root, "own-designs")],
                  f"the listed folder given with --designs: {chosen}, {stopped}")
            _chosen, _out, stopped = captured(parts.design_folders, [os.path.join(root, "cloud-designs")], root)
            check(stopped is not None and "not a folder of the parts library's designs" in stopped,
                  f"a folder outside the list given with --designs is not refused: {stopped}")
        finally:
            parts.PARTS_DESIGN_FOLDERS = listed
        _chosen, _out, stopped = captured(parts.design_folders, [gridfinity], libraries)
        check(stopped is not None and "not a folder of the parts library's designs" in stopped,
              f"the Gridfinity folder given with --designs is not refused: {stopped}")

        # A dry generation of 2.13.0: the generators, the library index and
        # check are stand-ins, the folders of designs as make-parts-library.py
        # chooses them, the materials and print profiles copied.
        library = os.path.join(scratch, "parts")
        os.makedirs(library)
        steps, built = [], []

        def run(command, what):
            steps.append(what)
            if what == "make-fastener-library.py":
                write(os.path.join(library, "mitcad-library.json"),
                      json.dumps({"id": "mitcad-parts", "version": VERSION, "components": []}) + "\n")
                write(os.path.join(library, "SOURCES.md"), "# Sources\n\nThe fasteners.\n")
            elif what == "make-profile-library.py":
                write(os.path.join(library, "SOURCES.md"), "# Sources\n\nThe BUILD parts.\n")
            return ""

        def build(cli, folder, out, work_folder, render_worker=None, render=True, rows=True):
            built.append(folder)
            return [], ""

        parts.run = run
        parts.script_designs.build = build
        saved_argv = sys.argv
        sys.argv = ["make-parts-library.py", "--cli", os.path.join(scratch, "no-cli"), "--source",
                    os.path.join(scratch, "supplier"), "--out", library, "--work", scratch, "--version", VERSION,
                    "--no-render"]
        try:
            _result, out, stopped = captured(parts.main)
        finally:
            sys.argv = saved_argv
        check(stopped is None, f"the dry generation stopped: {stopped}\n{out}")
        check(steps == ["make-fastener-library.py", "make-profile-library.py", "the library index",
                        "the library check"],
              f"the dry generation's steps: {steps}")
        check(all(os.path.basename(f) in parts.PARTS_DESIGN_FOLDERS for f in built),
              f"folders outside the list built into the parts library: {built}")
        check(gridfinity not in built, "the Gridfinity designs built into the parts library")
        made = files_of(library)
        check(not os.path.exists(os.path.join(library, "gridfinity")), "the parts library has a gridfinity/ folder")
        check(not [f for f in made if "gridfinity" in f.lower()],
              f"Gridfinity files in the parts library: {[f for f in made if 'gridfinity' in f.lower()]}")
        check(any(f.startswith("materials/") for f in made), f"the materials were not copied: {made}")
        for name in ("mitcad-library.json", "README.md", "SOURCES.md", "LICENSE"):
            try:
                with open(os.path.join(library, name), encoding="utf-8") as f:
                    text = f.read()
            except OSError as e:
                check(False, f"the dry generation wrote no {name}: {e}")
                continue
            check("gridfinity" not in text.lower(), f"the parts library's {name} names Gridfinity")
        check(f"- {VERSION}:" in parts.README_TEXT, f"the README's notes have no {VERSION}")
        doc = " ".join((parts.__doc__ or "").split())
        start = doc.find(f"{VERSION} adds")
        notes = doc[start:doc.find("2.12.0", start)] if start >= 0 else ""
        check(notes, f"make-parts-library.py's version notes have no {VERSION}")
        check("gridfinity" not in notes.lower() and "command scripts" not in notes,
              f"make-parts-library.py's notes of {VERSION} name the Gridfinity designs: {notes}")
    if FAILURES:
        sys.exit("parts library folders: FAILED:\n" + "\n".join(FAILURES))
    print("parts library folders: ok")


if __name__ == "__main__":
    main()
