# SPDX-License-Identifier: MIT
"""Builds Mitcad's parts library (mitcad-parts), the one library of the parts
Mitcad offers: the metric fasteners (make-fastener-library.py, CC0-1.0),
the BUILD tab's slot profiles, connectors, nuts, caps, panels and linear
parts (make-profile-library.py) and the designs kept as command scripts in
the folders of tools/libraries that PARTS_DESIGN_FOLDERS names
(script_designs.py, mitcad#2691) in one folder with one manifest. The
library is MIT; the fasteners keep CC0-1.0 as their own licence.

Only the folders that PARTS_DESIGN_FOLDERS lists go in (mitcad#4435): a
folder of tools/libraries with a designs.json that is not on the list is
left out, and said so, and one given with --designs is refused. The
Gridfinity designs (tools/libraries/gridfinity) are not the parts
library's: MitCad Cloud's Community library publishes them, built into a
library of their own with script_designs.py.

    python3 make-parts-library.py --cli build/dev/tools/cli/mitcad-cli \\
        --source <folder of the supplier's files> --out <clone of the parts repository> \\
        [--groups tools/libraries/profiles] [--version 2.14.0] [--work <folder>] [--no-render] [--commit] \\
        [--render-worker build/dev/app/mitcad-render] [--rerender] [--designs <folder>]...

Before it records anything, it reports the packed history a Fetch of the
library gets with the new version against the limit of a fetched library
(library_size.py, mitcad#4270), warns while little room is left, and stops
when the version would be over it. The generators keep the library's
designs and previews that hold and show the same as the new ones
(library_keep.py), so that a version adds what changed, not a new copy of
every file.

--out is a clone of the parts repository (the fastener library until
1.0.0), or a new folder. Its earlier versions stay: with --commit the
result is recorded on top of what the clone has and tagged v<version>.
A version is tagged once: with --commit a --version whose tag the clone
already has is refused before anything is made (library_tags.py,
mitcad#1372). The version is 2.0.0 for the first parts library, since the library's id
changed (mitcad-fasteners became mitcad-parts); designs that recorded the
fasteners at 1.0.0 keep reading them from the same repository. The
default version is the next one to publish: 2.14.0 adds the connections, the
ways of joining two slot profiles (mitcad#7472), set, button, pan, shoulder,
tapping and thumb screws and fine pitch sizes (mitcad#6003, mitcad#6122),
hexagon flange screws, smooth and serrated (mitcad#8143), the
option Material of the fasteners (mitcad#6242, mitcad#6333), and the machine
elements drawn from standards' dimensions (mitcad#6750; 2.13.0 added the inch hex cap
screws, hex nuts and plain washers, mitcad#3195, and the US dimensional
lumber in nominal inch sizes, mitcad#3210; 2.12.0 gave every part cut
to length a length option with its stock lengths, mitcad#1950; 2.11.0 added
the square and rectangular steel tubes to ASTM A500 in inch sizes and a square and a
rectangular steel tube of a typed size, mitcad#1328; 2.10.0 gave the
fasteners their mount frames, mitcad#1197; 2.9.0 made each
fastener one component of its ISO and DIN standard, its rows tagged with
their standards and the suppliers' articles, mitcad#949; 2.8.0 added the ISO
screws, nuts and washers M1.6 to M2.5 and M14 to M24, mitcad#900; 2.7.0 added
the steel tubes, round, square and rectangular to EN 10219-2, square and
rectangular to EN 10305-5, mitcad#873 and mitcad#892, and round stainless
tubes in the sizes of EN ISO 1127, mitcad#892).
"""

import argparse
import json
import os
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import library_manifest  # noqa: E402
import library_size  # noqa: E402
import library_tags  # noqa: E402
import script_designs  # noqa: E402

HERE = os.path.dirname(os.path.abspath(__file__))
LIBRARY_ID = "mitcad-parts"
LIBRARY_NAME = "MitCad parts"


def fail(message):
    sys.exit(f"make-parts-library: {message}")


def run(command, what):
    """Runs a step, its output shown; a failure stops the build."""
    result = subprocess.run([str(c) for c in command], capture_output=True, text=True, encoding="utf-8",
                            errors="replace")
    sys.stdout.write(result.stdout)
    sys.stderr.write(result.stderr)
    if result.returncode != 0:
        fail(f"{what} failed with exit status {result.returncode}")
    return result.stdout


def read(path):
    try:
        with open(path, encoding="utf-8") as f:
            return f.read()
    except OSError:
        return ""


def write(path, text):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(text)


PRINT_LIBRARY = os.path.join(HERE, "print-library")
# The folders of the materials and print profiles and their lists in the
# manifest (mitcad#640, docs/libraries.md).
PRINT_FOLDERS = [("materials", "materials"), ("print/printers", "printers"),
                 ("print/processes", "processes")]


def add_print_library(out, manifest):
    """Copies the materials and print profiles (tools/libraries/print-library)
    into the library and lists them in the manifest, each id once."""
    for folder, field in PRINT_FOLDERS:
        source = os.path.join(PRINT_LIBRARY, *folder.split("/"))
        items = []
        for root, _dirs, files in sorted(os.walk(source)):
            for name in sorted(files):
                if not name.endswith(".json"):
                    continue
                relative = os.path.relpath(os.path.join(root, name), PRINT_LIBRARY).replace(os.sep, "/")
                text = read(os.path.join(root, name))
                item = json.loads(text)
                data = item.get("material") or item.get("profile") or {}
                if relative != f"{folder}/{data.get('id')}.json":
                    fail(f"{relative} is not the file of its item {data.get('id')}")
                target = os.path.join(out, *relative.split("/"))
                os.makedirs(os.path.dirname(target), exist_ok=True)
                write(target, text)
                items.append({"id": data["id"], "path": relative})
        manifest[field] = items
    return manifest


def measure_size(out, scratch, version, commit):
    """Reports the library's packed history with this version against the
    limit (library_size.py) and stops, before anything is recorded, when
    it would be over it."""
    if not os.path.isdir(os.path.join(out, ".git")):
        print(f"packed history: not measured, {out} is no git repository (run with --commit to record it)")
        return
    try:
        maximum = library_size.limit()
        sizes = library_size.measure(out, scratch)
    except library_size.SizeError as e:
        fail(f"the packed size of the library could not be measured: {e}")
    lines, _warn, over = library_size.report(sizes, maximum, version)
    for line in lines:
        print(line)
    if over:
        fail("the library would be too large to fetch; " + ("nothing was recorded" if commit else
                                                             "its files are written, not recorded"))


def section(text, title):
    """A generator's SOURCES.md as a section of the library's: its title
    replaced, its headings one level down."""
    lines = text.strip().splitlines()
    if lines and lines[0].startswith("# "):
        lines = lines[1:]
    lines = ["#" + line if line.startswith("#") else line for line in lines]
    return f"## {title}\n" + "\n".join(lines).strip("\n") + "\n"


LICENSE_TEXT = """MitCad parts: licences

The library as a whole, and every part without a licence of its own (the
slot profiles, connectors, nuts, caps, panels and linear parts of the
BUILD tab, its timber members, wood fasteners, brackets, hangers, post
bases and sheets, and its steel tubes), is licensed under the MIT licence:

Copyright (c) 2026 MitCad contributors

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in all
copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN THE
SOFTWARE.

The fasteners (the screws, nuts and washers to ISO, DIN and ASME standards
and the blind rivet nuts: screws/, nuts/iso*.mitcad, nuts/inch-*.mitcad,
washers/, rivet-nuts/, their tables and images) name CC0-1.0 as their own
licence in the manifest: they are dedicated to the public domain under Creative Commons Zero v1.0 Universal.
CC0-1.0's text: https://creativecommons.org/publicdomain/zero/1.0/legalcode
"""

README_TEXT = f"""# {LIBRARY_NAME}

MitCad's library of parts: ISO metric screws, nuts and washers, and inch hex
cap screws, hex nuts and plain washers (UNC and UNF), each standard one
design with a table of its sizes; and the BUILD tab's slot profiles,
connectors, nuts, caps, panels and linear parts, parametric (a profile is
cut to any length), each naming its supplier and part number, the bearings,
shafts, guides, gears, belts and pulleys drawn from the standards and
published dimensions SOURCES.md names; timber
members, wood fasteners, brackets, joist hangers, post bases and sheets in
industry-standard sizes, modelled from their dimensions, and US dimensional
lumber in nominal inch sizes (2x4 and the others) at their surfaced size; round,
square and rectangular steel tubes in the sizes of EN 10219-2 and
EN 10305-5, round stainless tubes in the sizes of EN ISO 1127, square
and rectangular steel tubes to ASTM A500 (HSS) in inch sizes, and a
square and a rectangular steel tube of any size you type.

In MitCad: Libraries, add this repository's URL, Fetch; then Insert
Component from Library, or the BUILD tab's pickers. Designs record the
version they use.

The screws, nuts, washers and wood fasteners have mount frames: with a
hole's rim or round face selected (or clicked), Insert from Library seats
one there, its head or bearing face on the face, joined to the hole.

This repository was the fastener library (mitcad-fasteners) up to 1.0.0;
from 2.0.0 it is the parts library. Designs made with the fastener library
keep reading their parts at the versions they recorded.

What the recent versions added (Update in MitCad's library browser fetches
the newest):

- 2.14.0: ready connections of slot profiles, with their connector, screws and
  the holes in both profiles, for Connection and Connector in the Build tab;
  set, button head, pan head, shoulder, tapping and thumb screws, hexagon head
  bolts with a partial thread, hexagon flange screws, smooth (M5 to M20) and
  serrated (M5 to M12), countersunk screws with a cross recess, slot or
  hexalobular drive, and metric fine pitch sizes; the option Material of the
  screws, nuts and washers; the bearings, shafts, guides, gears, belts and
  pulleys drawn from standards and published dimensions; a butt hinge whose
  leaves turn.
- 2.13.0: the inch hex cap screws (ASME B18.2.1),
  hex nuts (ASME B18.2.2) and plain washers (ASME B18.22.1), 1/4 to 3/4 in,
  UNC and UNF (search inch or hex bolt); and US dimensional lumber in the
  nominal sizes 1x2 to 6x6, made at the surfaced dry size of PS 20 (a 2x4
  is 1-1/2 x 3-1/2 in; search 2x4 or lumber); and the metal Build parts
  are placed of their metal: the slot profiles and the aluminium plates,
  brackets and nuts Aluminum, the stainless tube Stainless Steel.
- 2.12.0: a length for every part cut to length (profiles, tubes, timber,
  rails, strips and panels), typed or chosen from its stock lengths.
- 2.11.0: the square and rectangular steel tubes to ASTM A500 (HSS) in inch
  sizes (search A500 or HSS), and a square and a rectangular steel tube of
  any size you type.
- 2.10.0: the mount frames of the screws, nuts and washers.
- 2.9.0: each fastener one component of its ISO and DIN standard, its rows
  tagged with their standards and the suppliers' articles.
- 2.8.0: the ISO screws, nuts and washers M1.6 to M2.5 and M14 to M24.
- 2.7.0: the steel tubes, round, square and rectangular to EN 10219-2,
  square and rectangular to EN 10305-5, and round stainless tubes in the
  sizes of EN ISO 1127.

Licences: the library MIT, the fasteners CC0-1.0 (LICENSE). Where the parts
come from: SOURCES.md.
"""


# The folders of tools/libraries whose designs kept as command scripts
# belong to the parts library, by name (mitcad#4435). A folder with a
# designs.json that is not listed here is never built into it, so that a
# new folder of designs published elsewhere (the Gridfinity designs are
# MitCad Cloud's Community library's) does not land in the parts library
# by default. None at 2.14.0.
PARTS_DESIGN_FOLDERS = ()


def design_folders(requested, root=HERE):
    """The folders of designs kept as command scripts that go into the parts
    library: the --designs folders given, each one that PARTS_DESIGN_FOLDERS
    lists (another is refused), or without them the listed folders of
    `root` that have a designs.json. A folder of `root` with a designs.json
    that the list does not name is left out, and said so."""
    own = {os.path.normcase(os.path.abspath(os.path.join(root, name))) for name in PARTS_DESIGN_FOLDERS}
    if requested:
        chosen = [os.path.abspath(f) for f in requested]
        for folder in chosen:
            if os.path.normcase(folder) not in own:
                fail(f"{folder} is not a folder of the parts library's designs (PARTS_DESIGN_FOLDERS); "
                     "build a library of its own with script_designs.py")
        return chosen
    chosen = []
    for folder in script_designs.folders(root):
        if os.path.normcase(os.path.abspath(folder)) in own:
            chosen.append(folder)
        else:
            print(f"{os.path.basename(folder)}: left out, not a folder of the parts library's designs")
    return chosen


def main():
    # The parts' names and source paths are UTF-8 (a supplier's file names);
    # a console in another code page must not stop the build.
    for stream in (sys.stdout, sys.stderr):
        stream.reconfigure(encoding="utf-8", errors="replace")
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True, help="mitcad-cli")
    parser.add_argument("--source", required=True, help="the folder of the supplier's files (never copied)")
    parser.add_argument("--out", required=True, help="a clone of the parts repository, or a new folder")
    parser.add_argument("--groups", default=os.path.join(HERE, "profiles"), help="the profile parts' group files")
    parser.add_argument("--version", default="2.14.0", help="the library's version")
    parser.add_argument("--designs", action="append", default=[],
                        help="a folder of designs kept as command scripts, one that PARTS_DESIGN_FOLDERS "
                             "lists (default: every listed folder of tools/libraries with a designs.json)")
    parser.add_argument("--work", help="folder for intermediate files (default: next to --out)")
    parser.add_argument("--no-render", action="store_true", help="passed to both generators")
    parser.add_argument("--render-worker", help="mitcad-render for the previews, passed to both generators")
    parser.add_argument("--rerender", action="store_true",
                        help="render every fastener's preview, also those whose design did not change")
    parser.add_argument("--strict", action="store_true",
                        help="passed to both generators: fail when a fastener's preview, thread or rounding "
                             "fell back")
    parser.add_argument("--commit", action="store_true",
                        help="record the folder as a git version on top of the clone's and tag it v<version>")
    args = parser.parse_args()

    out = os.path.abspath(args.out)
    if args.commit:
        # A version is tagged once (mitcad#1372): one the clone already has
        # is refused before anything is made.
        library_tags.refuse_existing_tag(out, args.version, "make-parts-library")
    # The folders of designs kept as command scripts that belong to the parts
    # library (mitcad#4435): another given with --designs is refused before
    # anything is made.
    folders = design_folders(args.designs)
    work =["--work", os.path.abspath(args.work)] if args.work else []
    python = sys.executable
    # The previews (mitcad#526): rendered with the worker, or drawn.
    render = ((["--no-render"] if args.no_render else []) + (["--rerender"] if args.rerender else [])
              + (["--render-worker", os.path.abspath(args.render_worker)] if args.render_worker else [])
              + (["--strict"] if args.strict else []))
    # 1. The fasteners, with a manifest of their own.
    run([python, os.path.join(HERE, "make-fastener-library.py"), "--cli", args.cli, "--out", out,
         "--version", args.version] + work + render, "make-fastener-library.py")
    fasteners = read(os.path.join(out, "SOURCES.md"))
    # 2. The BUILD parts into the same manifest; this checks the folder.
    run([python, os.path.join(HERE, "make-profile-library.py"), "--cli", args.cli, "--source", args.source,
         "--out", out, "--groups", args.groups, "--version", args.version, "--merge"]
        + work + render, "make-profile-library.py")
    profiles = read(os.path.join(out, "SOURCES.md"))
    # 3. The designs kept as command scripts (mitcad#2691) of the folders
    # that belong to the parts library (chosen above, mitcad#4435), each
    # folder's sources a section of the library's.
    scripted = ""
    cli = os.path.abspath(args.cli) if os.path.exists(args.cli) else args.cli
    worker = os.path.abspath(args.render_worker) if args.render_worker else None
    scratch = os.path.abspath(args.work) if args.work else os.path.dirname(out)
    try:
        for folder in folders:
            added, sources = script_designs.build(cli, folder, out, scratch, worker, not args.no_render)
            print(f"{os.path.basename(folder)}: {', '.join(added)}")
            if sources:
                scripted += "\n" + section(sources, f"Designs of {os.path.basename(folder)}")
    except script_designs.DesignError as e:
        fail(str(e))
    # 4. One licence note, README and sources for all.
    write(os.path.join(out, "LICENSE"), LICENSE_TEXT)
    write(os.path.join(out, "README.md"), README_TEXT)
    write(os.path.join(out, "SOURCES.md"),
          "# Sources of the parts\n\n" + section(fasteners, "Fasteners") + "\n"
          + section(profiles, "BUILD parts") + scripted + "\n"
          + section(read(os.path.join(PRINT_LIBRARY, "SOURCES.md")), "Materials and print profiles"))
    with open(os.path.join(out, "mitcad-library.json"), encoding="utf-8") as f:
        manifest = json.load(f)
    if manifest.get("id") != LIBRARY_ID:
        fail(f"the manifest's id is {manifest.get('id')}, not {LIBRARY_ID}")
    # 5. The materials and print profiles (mitcad#640), listed in the
    # manifest.
    manifest = add_print_library(out, manifest)
    # The fastener library this repository was up to 1.0.0 (mitcad#949): an
    # index that still offers it, or a clone of it, is not listed beside
    # this library.
    manifest["replaces"] = ["mitcad-fasteners"]
    try:
        library_manifest.write_manifest(os.path.join(out, "mitcad-library.json"), manifest, ensure_ascii=False)
    except library_manifest.ManifestError as e:
        fail(str(e))
    # What MitCad lists of the designs (sizes, options, part numbers), kept
    # beside the manifest (mitcad#6102); the check holds it to the designs.
    run([args.cli, "library", "index", out], "the library index")
    run([args.cli, "library", "check", out], "the library check")
    identity = ["-c", "user.name=Mitcad developers", "-c", "user.email=devs@mitcad.org"]
    if args.commit and not os.path.isdir(os.path.join(out, ".git")):
        run(["git", "init", "-q", "-b", "main", out], "git init")
    # 6. The packed history a Fetch gets with this version, against the
    # limit of a fetched library (mitcad#4270, library_size.py); over it,
    # nothing is recorded.
    measure_size(out, scratch, args.version, args.commit)
    if args.commit:
        run(["git", "-C", out, "add", "-A"], "git add")
        status = run(["git", "-C", out, "status", "--porcelain"], "git status")
        if status.strip():
            run(["git", "-C", out] + identity + ["commit", "-q", "-m", f"{LIBRARY_NAME} {args.version}"],
                "git commit")
        run(["git", "-C", out] + identity + ["tag", "-a", library_tags.tag_of(args.version), "-m",
                                              f"{LIBRARY_NAME} {args.version}"], "git tag")
    print(f"{LIBRARY_ID} {args.version}: {len(manifest.get('components') or [])} components in {out}")


if __name__ == "__main__":
    main()
