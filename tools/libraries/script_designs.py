# SPDX-License-Identifier: MIT
"""Library designs kept as command scripts (mitcad#2691): a folder of
tools/libraries with a `designs.json` lists designs, each a JSON command
script as `mitcad-cli run` takes it, with its entry in the library's
manifest. This step builds every such design and adds it to a library
folder; make-parts-library.py runs it for the folders that belong to the
parts library (its PARTS_DESIGN_FOLDERS, mitcad#4435; the others are left
out of it), and it runs on its own for a library of one's own, such as
the Gridfinity designs that MitCad Cloud's Community library publishes:

    python3 script_designs.py --cli build/dev/tools/cli/mitcad-cli --out <library folder> \\
        [--designs tools/libraries/<folder>]... [--work <folder>] [--render-worker <mitcad-render>] \\
        [--no-render] [--no-rows] [--jobs 4]

`designs.json`:

    {"categories": [{"id": "storage", "name": "Workshop/Storage"}],
     "sources": "SOURCES.md",
     "components": [{"id": "cable-box", "script": "cable-box.json", "name": "Cable box",
                     "category": "storage", "designation": "Cable box {Width}x{Depth}",
                     "description": "...", "keywords": ["box"], "license": "MIT",
                     "preview": {"commands": [{"cmd": "configure", "values": {"Lid": "open"}}],
                                 "up": [0, 0, 1], "appearance": "plastic_blue"}}]}

`preview` (optional) sets up the picture, on a copy of the design only:
`commands` run on it first (a configuration that shows the part best),
`up` the part's direction that is up in the picture (default: guessed from
its shape, library_previews.part_axis), `appearance` its surface (a finish
of library_previews.FINISHES, a library appearance id or a definition;
default: the design's own).

`library_version` (optional, mitcad#6271) is the version of the library
that the folder is on its own; built alone into a library folder, it is
written into the manifest. Its notes are the folder's CHANGES.md.

For each design the script is run on a new design (`run --save`), every
feature of the result must be computed without an error, and so must the
design in each of its configuration rows (unless --no-rows; the rows
applied in turn on the design opened once, check_design). Its
manifest entry is made by `mitcad-cli library add` in a library of the
work folder, so that the mount frames are listed as the application
lists them, and copied with the design and its preview into --out; the
threads that the script adds are modelled in the picture (mitcad#6716),
and a design that `threaded` names as having one must have it. The
description, the categories and the folder's sources are this file's.
Nothing here knows what the designs are. --jobs makes several
designs at the same time, each in a folder and a library of its own.
"""

import argparse
import concurrent.futures
import json
import os
import shutil
import subprocess
import sys
import tempfile

HERE = os.path.dirname(os.path.abspath(__file__))
sys.path.insert(0, HERE)
import library_previews as previews  # noqa: E402
import library_keep  # noqa: E402
import library_manifest  # noqa: E402

# The entry's fields `library add` takes as options; the others are
# copied into the entry after it.
ADD_OPTIONS = ("name", "category", "standard", "license", "designation")
# `not_sectioned` (mitcad#3228): a design drawn whole in drawing sections
# (a pin, a key, a ball; docs/libraries.md).
ENTRY_FIELDS = ("description", "supplier", "part_number", "supplier_url", "non_printable", "not_sectioned")


# Set by --experimental: mitcad-cli runs with the unfinished features too
# (docs/experimental.md), for scripts that use one.
EXPERIMENTAL = False


class DesignError(Exception):
    """A design that cannot be built or added: the step stops."""


def run(command, what, cwd=None):
    if EXPERIMENTAL:
        command = [command[0], "--experimental", *command[1:]]
    result = subprocess.run([str(c) for c in command], capture_output=True, text=True, encoding="utf-8",
                            errors="replace", cwd=cwd)
    if result.returncode != 0:
        tail = "\n".join((result.stdout + result.stderr).strip().splitlines()[-12:])
        raise DesignError(f"{what} failed with exit status {result.returncode}:\n{tail}")
    return result.stdout


def read_json(path, what):
    try:
        with open(path, encoding="utf-8") as f:
            return json.load(f)
    except (OSError, ValueError) as e:
        raise DesignError(f"{what} cannot be read: {e}")


def write_json(path, value):
    with open(path, "w", encoding="utf-8", newline="\n") as f:
        f.write(json.dumps(value, indent=2, ensure_ascii=False) + "\n")


def folders(root):
    """The folders of `root` that hold a designs.json, sorted."""
    found = []
    for name in sorted(os.listdir(root)):
        folder = os.path.join(root, name)
        if os.path.isfile(os.path.join(folder, "designs.json")):
            found.append(folder)
    return found


def failed(report):
    """The features of an `info --json` or `run --json` report that failed."""
    timeline = report.get("timeline") if isinstance(report, dict) else None
    features = timeline.get("features") if isinstance(timeline, dict) else timeline
    return [f"{f.get('name')}: {f.get('error') or f.get('status')}" for f in features or []
            if isinstance(f, dict) and f.get("status") == "error"]


def no_failed_feature():
    """The expectation that no feature of the timeline failed (as `failed`
    reads a report), with the timeline in the message when it fails."""
    return {"expect": {"query": {"query": "timeline"}, "at": "features", "none": {"status": "error"},
                       "explain": [{"query": "timeline"}]}}


def check_threads(entry, threads):
    """A design that has a thread in reality (`threaded`) has a thread
    feature (mitcad#6716)."""
    missing = previews.without_thread(entry.get("threaded"), threads)
    if missing:
        raise DesignError(f"{entry['id']}: {missing}")


def check_design(cli, design, scratch, rows=True):
    """Every feature of the design computed, in each configuration row too.

    One `mitcad-cli run` on the design opened once (mitcad#5994: a process
    per row opened and recomputed the design again for each): the design
    as saved is checked first, then each row is applied in turn and
    checked. A row is so applied after the row before it, not on a design
    freshly opened: the switch from that row is what is computed."""
    if not rows:
        report = json.loads(run([cli, "info", design, "--json"], f"mitcad-cli info {design}"))
        problems = failed(report)
        if problems:
            raise DesignError(f"{os.path.basename(design)}: " + "; ".join(problems))
        return 0
    table = read_json(design, design).get("configurations") or {}
    names = [row.get("name") for row in table.get("rows") or [] if isinstance(row, dict) and row.get("name")]
    steps = [{"comment": "the design as saved"}, no_failed_feature()]
    for name in names:
        steps += [{"comment": f"configuration row {name}"}, {"cmd": "apply_configuration", "name": name},
                  no_failed_feature()]
    script = os.path.join(scratch, "rows.json")
    write_json(script, steps)
    out = run([cli, "run", script, "--open", design, "--json"],
              f"{os.path.basename(design)} as saved and in its rows {', '.join(names) or '(none)'}, in turn")
    try:
        report = json.loads(out)
    except ValueError:
        report = {}
    problems = failed(report)
    if problems:
        raise DesignError(f"{os.path.basename(design)}, row {names[-1] if names else '(none)'}: "
                          + "; ".join(problems))
    return len(names)


def picture_design(cli, design, entry, scratch):
    """The design the picture is rendered from: `design` itself, or a copy
    set up by the entry's `preview` (its commands, then its appearance)."""
    setup = entry.get("preview") or {}
    if not setup.get("commands") and not setup.get("appearance"):
        return design
    picture = os.path.join(scratch, f"{entry['id']}-picture.mitcad")
    shutil.copyfile(design, picture)
    if setup.get("commands"):
        script = os.path.join(scratch, f"{entry['id']}-picture.json")
        with open(script, "w", encoding="utf-8", newline="\n") as f:
            json.dump(setup["commands"], f, indent=1)
        staged = os.path.join(scratch, f"{entry['id']}-picture-set.mitcad")
        run([cli, "run", script, "--open", picture, "--save", staged], f"the picture's commands of {entry['id']}",
            cwd=scratch)
        shutil.move(staged, picture)
    if setup.get("appearance"):
        previews.apply_appearance(cli, picture, setup["appearance"], scratch, entry.get("name") or entry["id"])
    return picture


def make_design(cli, folder, out, entry, scratch, render_worker, studio, rows):
    """Makes one design of `folder` and copies it and its picture into the
    library's folder `out`; `scratch` is a folder of the design's own for
    its intermediate files. (Its component in the manifest, the lines to
    print.)"""
    lines = []
    cid, script = entry.get("id"), entry.get("script")
    if not cid or not script or not entry.get("name"):
        raise DesignError(f"{folder}/designs.json: a component needs id, script and name")
    staging = os.path.join(scratch, "library")
    run([cli, "library", "init", staging, "--id", "script-designs", "--name", "Script designs"],
        "mitcad-cli library init")
    design = os.path.join(scratch, f"{cid}.mitcad")
    run([cli, "run", os.path.join(folder, script), "--save", design], f"the script {script}", cwd=scratch)
    checked = check_design(cli, design, scratch, rows)
    threads = previews.thread_commands(read_json(os.path.join(folder, script), script))
    check_threads(entry, threads)
    command = [cli, "library", "add", staging, design, "--id", cid]
    for key in ADD_OPTIONS:
        if entry.get(key):
            command += [f"--{key}", entry[key]]
    for keyword in entry.get("keywords") or []:
        command += ["--keyword", keyword]
    if studio:
        try:
            image, how = previews.render_preview(cli, picture_design(cli, design, entry, scratch), scratch,
                                                 render_worker, up=(entry.get("preview") or {}).get("up"),
                                                 threads=threads)
            if "rendered without" in how:
                raise DesignError(f"{cid}: its picture was {how}")
            png = os.path.join(scratch, f"{cid}.png")
            with open(png, "wb") as f:
                f.write(image)
            command += ["--preview", png]
            lines.append(f"preview {cid}: {how}")
        except previews.PreviewError as e:
            lines.append(f"warning: {cid}: no preview ({e})")
    run(command, f"mitcad-cli library add {cid}")
    staged = read_json(os.path.join(staging, "mitcad-library.json"), "the staging manifest")
    made = next(c for c in staged.get("components") or [] if c.get("id") == cid)
    for key in ENTRY_FIELDS:
        if key in entry:
            made[key] = entry[key]
    # The library's design and picture are kept where the new ones
    # hold and show the same (mitcad#4270: a rewritten copy stays in
    # the library's history, which every Fetch gets).
    if made.get("path"):
        target = os.path.join(out, *made["path"].split("/"))
        os.makedirs(os.path.dirname(target), exist_ok=True)
        if library_keep.copy_design(cli, os.path.join(staging, *made["path"].split("/")), target, scratch):
            lines.append(f"design {cid}: kept (the same design)")
    if made.get("preview"):
        target = os.path.join(out, *made["preview"].split("/"))
        os.makedirs(os.path.dirname(target), exist_ok=True)
        with open(os.path.join(staging, *made["preview"].split("/")), "rb") as f:
            picture, same = library_keep.keep_picture(library_keep.read_old(target), f.read())
        with open(target, "wb") as f:
            f.write(picture)
        if same:
            lines.append(f"preview {cid}: kept, the same picture")
    lines.append(f"made {cid} ({script}; {checked} rows checked)")
    return made, lines

def build(cli, folder, out, work, render_worker=None, render=True, rows=True, jobs=1):
    """Builds the designs of `folder`, `jobs` of them at a time, and adds
    them to the library in `out`, whose manifest exists. Returns the ids
    added and the folder's sources text (empty without one)."""
    spec = read_json(os.path.join(folder, "designs.json"), f"{folder}/designs.json")
    components = spec.get("components") or []
    if not components:
        raise DesignError(f"{folder}/designs.json lists no components")
    manifest_path = os.path.join(out, "mitcad-library.json")
    manifest = read_json(manifest_path, "the library's manifest")
    studio = False
    if render:
        studio, reason = previews.renderer_available(cli, render_worker)
        if not studio:
            print(f"warning: no render worker ({reason}); the designs of {folder} have no previews")
    added = []
    with tempfile.TemporaryDirectory(prefix=".script-designs-", dir=work) as scratch:
        def make(numbered):
            number, entry = numbered
            own = os.path.join(scratch, str(number))
            os.makedirs(own)
            return make_design(cli, folder, out, entry, own, render_worker, studio, rows)

        # The designs do not depend on each other (mitcad#8044); the manifest
        # and the output have them in the order of designs.json.
        with concurrent.futures.ThreadPoolExecutor(max_workers=jobs) as pool:
            for made, lines in pool.map(make, enumerate(components)):
                print("\n".join(lines), flush=True)
                cid = made["id"]
                components_out = [c for c in manifest.get("components") or [] if c.get("id") != cid]
                manifest["components"] = components_out + [made]
                added.append(cid)
    # The folder's categories, each once, the library's own kept.
    known = {c.get("id") for c in manifest.get("categories") or []}
    for category in spec.get("categories") or []:
        if category.get("id") not in known:
            manifest.setdefault("categories", []).append(category)
    try:
        library_manifest.write_manifest(manifest_path, manifest, ensure_ascii=False)
    except library_manifest.ManifestError as e:
        raise DesignError(str(e)) from e
    sources = ""
    if spec.get("sources"):
        try:
            with open(os.path.join(folder, spec["sources"]), encoding="utf-8") as f:
                sources = f.read()
        except OSError as e:
            raise DesignError(f"{folder}: its sources cannot be read: {e}")
    return added, sources


def set_library_version(folder, out):
    """The folder's `library_version` into the manifest in `out`, when it
    names one."""
    version = read_json(os.path.join(folder, "designs.json"), f"{folder}/designs.json").get("library_version")
    if version:
        path = os.path.join(out, "mitcad-library.json")
        manifest = read_json(path, "the library's manifest")
        manifest["library_version"] = version
        write_json(path, manifest)
        print(f"library version {version}")


def main():
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument("--cli", required=True, help="mitcad-cli")
    parser.add_argument("--out", required=True, help="a library folder (mitcad-cli library init makes one)")
    parser.add_argument("--designs", action="append", default=[],
                        help="a folder with a designs.json (default: every such folder of tools/libraries)")
    parser.add_argument("--work", help="folder for intermediate files (default: next to --out)")
    parser.add_argument("--render-worker", help="mitcad-render for the previews")
    parser.add_argument("--no-render", action="store_true", help="no previews")
    parser.add_argument("--no-rows", action="store_true", help="do not build the designs in each row")
    parser.add_argument("--jobs", type=int, default=1, help="how many designs are made at the same time (default 1)")
    parser.add_argument("--experimental", action="store_true",
                        help="run mitcad-cli with the unfinished features too, for scripts that use one")
    args = parser.parse_args()
    if args.jobs < 1:
        sys.exit("--jobs needs a number from 1")
    global EXPERIMENTAL
    EXPERIMENTAL = args.experimental
    out = os.path.abspath(args.out)
    work = os.path.abspath(args.work or os.path.dirname(out))
    os.makedirs(work, exist_ok=True)
    cli = os.path.abspath(args.cli) if os.path.exists(args.cli) else args.cli
    worker = os.path.abspath(args.render_worker) if args.render_worker else None
    try:
        chosen = [os.path.abspath(f) for f in args.designs] or folders(HERE)
        for folder in chosen:
            added, _ = build(cli, folder, out, work, worker, not args.no_render, not args.no_rows, args.jobs)
            print(f"{os.path.basename(folder)}: {', '.join(added)}")
        if len(chosen) == 1:
            set_library_version(chosen[0], out)
    except DesignError as e:
        sys.exit(f"script_designs: {e}")


if __name__ == "__main__":
    main()
