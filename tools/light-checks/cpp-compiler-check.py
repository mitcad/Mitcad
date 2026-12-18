#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""A branch's C and C++ files compiled with another compiler, syntax only (mitcad#5410).

The Linux release builds with the GCC of its build root (GCC 13 on Ubuntu
24.04), while the light C++ check compiles with the host's newer one.
Code one accepts can fail the other: bundle-dev-1005 returned a
`handle<Geom2d_BSplineCurve>` from a lambda whose result is a
`handle<Geom2d_Curve>`, which GCC 15 accepts and GCC 13 refuses. This
check compiles the changed files with `-fsyntax-only` by the compiler it
is given, with the flags of a warm build's compile_commands.json.

  cpp-compiler-check.py ROOT --compile-commands FILE [--from-tree DIR]
      (--compiler CMD | --build-root DIR [--home DIR])
      [--base REF] [--files F...] [--jobs N] [--list]

- `--compile-commands`: a configured build's compile_commands.json, made
  in the tree `--from-tree` (default: ROOT). A source path or include
  folder in that tree, not in its build folders, is read from ROOT
  instead; generated headers and the build's dependencies stay the
  build's.
- `--compiler CMD`: the compiler command (split as a shell would, e.g.
  `g++-13`), run on the host.
- `--build-root DIR`: the build root's `c++` (`cc` for C), run inside the
  root through ROOT/tools/dev-env/build-root.sh with the folders it needs
  bound at their paths (`--home`: the root's home folder, default
  ROOT/build/cpp-compiler-check/home).
- The files: the C and C++ sources the branch changed (and, for a changed
  header, the source of the same stem), or `--files`; each needs a compile
  command for itself or, for a new file, one of its folder's.

A file fails on an error or a warning (the release counts warnings as
failures): each line of the compiler's that says `error:` or `warning:` is
a finding. Exit 0 when every file compiled cleanly, 1 when one did not, 2
on a setup error. Run with `python3 -I`.
"""

import concurrent.futures
import json
import os
import re
import shlex
import subprocess
import sys

sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))

import lclib  # noqa: E402

CHECK = "cpp-compiler-check"
SOURCES = (".c", ".cc", ".cpp", ".cxx")
HEADERS = (".h", ".hh", ".hpp", ".hxx")
PATH_FLAGS = ("-isystem", "-iquote", "-idirafter", "-include", "-imacros", "-I")
ROOT_FOLDERS = ("/usr/", "/etc/", "/var/")
DIAGNOSTIC = re.compile(r"(^|\s)(fatal error|error|warning)(\[[^]]*\])?: ")


def entry_argv(entry):
    return list(entry["arguments"]) if "arguments" in entry else shlex.split(entry["command"])


class Mapper:
    """Moves the paths of the tree the commands were made in to ROOT, but
    not those of its build folders."""

    def __init__(self, tree, root, builds):
        self.tree = tree.rstrip("/")
        self.root = root.rstrip("/")
        self.builds = [b.rstrip("/") + "/" for b in builds]

    def __call__(self, path):
        if self.tree == self.root or not path.startswith(self.tree + "/"):
            return path
        if any(path.startswith(build) for build in self.builds):
            return path
        return self.root + path[len(self.tree):]


def command_for(entry, source, mapper, compiler):
    """The entry's command for `source` (absolute, in ROOT): `compiler`,
    -fsyntax-only, no output or dependency files, paths moved; and the
    absolute folders it reads."""
    argv = entry_argv(entry)
    while argv and os.path.basename(argv[0]) in ("ccache", "sccache"):
        argv = argv[1:]
    own = os.path.normpath(os.path.join(entry["directory"], entry["file"]))
    command = list(compiler(argv[0])) + ["-fsyntax-only"]
    folders = set()

    def moved(path):
        path = mapper(path)
        if os.path.isabs(path) and not path.startswith(ROOT_FOLDERS):
            folders.add(path if os.path.isdir(path) else os.path.dirname(path))
        return path

    args = argv[1:]
    i = 0
    placed = False
    while i < len(args):
        arg = args[i]
        i += 1
        if arg in ("-o", "-MF", "-MT", "-MQ") and i < len(args):
            i += 1
            continue
        if arg in ("-c", "-MD", "-MMD"):
            continue
        if arg in PATH_FLAGS and i < len(args):
            command += [arg, moved(args[i])]
            i += 1
            continue
        flag = next((f for f in PATH_FLAGS if arg.startswith(f) and len(arg) > len(f)), None)
        if flag:
            command.append(flag + moved(arg[len(flag):]))
            continue
        if os.path.normpath(os.path.join(entry["directory"], arg)) == own:
            command.append(source)
            placed = True
            continue
        command.append(arg)
    if not placed:
        command.append(source)
    folders.add(os.path.dirname(source))
    return command, folders


def collapse(folders):
    kept = []
    for folder in sorted(f for f in folders if os.path.isdir(f)):
        if not any(folder == other or folder.startswith(other + "/") for other in kept):
            kept.append(folder)
    return kept


def selected_sources(selection, root):
    names = selection.files(lambda name: name.endswith(SOURCES + HEADERS))
    out = set()
    for name in names:
        if name.endswith(SOURCES):
            out.add(name)
            continue
        stem = name.rsplit(".", 1)[0]
        for suffix in (".cpp", ".cc", ".cxx", ".c"):
            if os.path.isfile(os.path.join(root, stem + suffix)):
                out.add(stem + suffix)
    return sorted(out)


def main():
    made = lclib.parser(__doc__.split("\n")[0])
    made.add_argument("--compile-commands", required=True)
    made.add_argument("--from-tree")
    made.add_argument("--compiler")
    made.add_argument("--build-root")
    made.add_argument("--home")
    made.add_argument("--jobs", type=int, default=4)
    made.add_argument("--list", action="store_true")
    args = made.parse_args()
    if bool(args.compiler) == bool(args.build_root):
        raise lclib.SetupError("give --compiler or --build-root (one of them)")
    selection = lclib.Selection(args)
    root = selection.root
    tree = os.path.abspath(args.from_tree or root)
    if not os.path.isfile(args.compile_commands):
        raise lclib.SetupError(f"no {args.compile_commands}")
    with open(args.compile_commands, encoding="utf-8") as handle:
        entries = json.load(handle)
    by_file = {}
    by_folder = {}
    builds = set()
    for entry in entries:
        path = os.path.normpath(os.path.join(entry["directory"], entry["file"]))
        builds.add(os.path.normpath(entry["directory"]))
        if not path.startswith(tree + "/"):
            continue
        rel = os.path.relpath(path, tree).replace(os.sep, "/")
        by_file[rel] = entry
        by_folder.setdefault(os.path.dirname(rel), entry)
    # The build folders: those the commands run in, up to the one in the tree.
    build_roots = set()
    for build in builds:
        if build.startswith(tree + "/"):
            parts = os.path.relpath(build, tree).split(os.sep)
            build_roots.add(os.path.join(tree, parts[0]))
        else:
            build_roots.add(build)
    mapper = Mapper(tree, root, build_roots)

    if args.build_root:
        script = os.path.join(root, "tools", "dev-env", "build-root.sh")
        home = os.path.abspath(args.home or os.path.join(root, "build", CHECK, "home"))
        os.makedirs(home, exist_ok=True)

        def compiler(original):
            name = os.path.basename(original)
            return ["cc" if re.search(r"(^|-)(gcc|cc|clang)(-\d+)?$", name) else "c++"]
    else:
        given = shlex.split(args.compiler)

        def compiler(original):
            return given

    jobs = []
    skipped = []
    for rel in selected_sources(selection, root):
        entry = by_file.get(rel) or by_folder.get(os.path.dirname(rel))
        if entry is None:
            skipped.append(rel)
            continue
        command, folders = command_for(entry, os.path.join(root, rel), mapper, compiler)
        jobs.append((rel, entry["directory"], command, folders))
    for rel in skipped:
        print(f"skip {rel}: no compile command for it or its folder")
    if args.list:
        for rel, directory, command, _ in jobs:
            print(f"{rel}: (in {directory}) {shlex.join(command)}")
        return 0
    if not jobs:
        print(f"{CHECK}: no C or C++ source to compile")
        return 0

    def compile_one(job):
        rel, directory, command, folders = job
        if args.build_root:
            binds = collapse(folders | {root, directory, home})
            full = ["bash", script, "run"]
            for folder in binds:
                full += ["--bind", folder]
            full += [os.path.abspath(args.build_root), home, *command]
        else:
            full = command
        result = subprocess.run(full, cwd=directory, capture_output=True, text=True)
        return rel, result.returncode, result.stdout + result.stderr

    findings = []
    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
        for rel, status, output in pool.map(compile_one, jobs):
            lines = [line.replace(root + "/", "") for line in output.splitlines() if DIAGNOSTIC.search(line)]
            if status != 0 and not lines:
                lines = [f"{rel}: the compiler exited with {status}: " + " | ".join(output.splitlines()[-3:])]
            findings += lines
    what = "errors or warnings with " + (f"the build root's compiler ({args.build_root})" if args.build_root
                                         else f"the compiler {args.compiler}")
    return lclib.report(CHECK, findings, what)


if __name__ == "__main__":
    lclib.run(CHECK, main)
