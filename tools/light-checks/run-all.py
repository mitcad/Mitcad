#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Every light check of tools/light-checks on a worktree, in one command (mitcad#5410).

  run-all.sh WORKTREE [--base REF] [--only NAME,...] [--all]
      [--compile-commands FILE [--from-tree DIR] (--compiler CMD | --build-root DIR)]

Runs the checks beside this script side by side on the branch's changed
files against --base (origin/dev), or with --all on the whole tree, and
prints its own command line, then one line per check (`ok`, `FAIL` with
the check's findings and the command that repeats it, `WARN` the same for
a check whose findings are warnings, or `skip` with why), in a fixed
order. The C++ check with another compiler (cpp-compiler) runs only when
a compiler and a compile_commands.json are given; the others
need nothing but the worktree, python3 and git. Exit 0 when no check
failed, 1 when one did, 2 on a usage error; a WARN is no failure.
"""

import argparse
import concurrent.futures
import os
import shlex
import subprocess
import sys

HERE = os.path.dirname(os.path.abspath(__file__))

# name, script, what it checks
CHECKS = [
    ("conflict-markers", "conflict-markers.py", "merge conflict markers"),
    ("cli-script-keys", "cli-script-keys.py", "CLI test scripts' command keys"),
    ("cpp-compiler", "cpp-compiler-check.py", "C/C++ with the release's compiler"),
    ("reference-lint", "reference-lint.py", "the API reference: sections, links, sizes, entries, manifest, examples"),
    ("query-purposes", "query-purposes.py", "external queries' purposes"),
    ("ui-window-sizes", "ui-window-sizes.py", "UI scripts' window sizes"),
    ("ui-windows-env", "ui-windows-env.py", "Windows UI tests' variables that Ui-StartApp overwrites"),
    ("ribbon-labels", "ribbon-labels.py", "toolbar labels of the layout's commands"),
    ("design-rows", "design-rows.py", "design rows that fail on purpose"),
    ("reference-tickets", "reference-tickets.py", "ticket references in the API reference"),
    ("api-schemas", "api-schemas.py", "permitted commands' JSON Schemas; fields changed without their schema"),
    ("ui-design-locks", "ui-design-locks.py", "Linux UI tests' fixed folders cleared of old design locks"),
    ("test-links", "test-links.py", "tests' calls of functions their program does not build"),
    ("ribbon-width", "ribbon-width.py", "translated toolbar labels' widths"),
    ("slow-steps-cmake", "slow-steps-cmake.py", "CMake scripts with IN_LIST or slow-steps.cmake: their CMake version"),
    ("settings-catalogue", "settings-catalogue.py", "the application's settings keys: their class in the catalogue"),
    ("ui-log-pipes", "ui-log-pipes.py", "UI tests' \"not logged\" checks that can pass although the line is there"),
    ("crate-reads", "crate-reads.py", "files outside core/ that a crate's tests open undeclared"),
]

# A check's exit status with warnings only (lclib.WARNED).
WARNED = 3

# Checks whose findings are warnings (mitcad#5806): printed as WARN, with
# the findings and the command that repeats them, but no failure.
WARN_ONLY = {"test-links"}


def main():
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("worktree")
    parser.add_argument("--base", default="origin/dev")
    parser.add_argument("--only", help="the checks to run, comma-separated: "
                        + ", ".join(name for name, _, _ in CHECKS))
    parser.add_argument("--all", action="store_true", help="every file of each check's kind")
    parser.add_argument("--compile-commands")
    parser.add_argument("--from-tree")
    parser.add_argument("--compiler")
    parser.add_argument("--build-root")
    parser.add_argument("--jobs", type=int, default=4)
    args = parser.parse_args()
    names = [name for name, _, _ in CHECKS]
    only = args.only.split(",") if args.only else names
    unknown = [name for name in only if name not in names]
    if unknown:
        parser.error("unknown check " + ", ".join(unknown) + "; the checks: " + ", ".join(names))
    worktree = os.path.abspath(args.worktree)
    if not os.path.isdir(worktree):
        parser.error(f"no folder {worktree}")
    print("run-all: " + shlex.join([os.path.basename(sys.executable), "-I", os.path.abspath(__file__)]
                                   + sys.argv[1:]))

    def command(name, script):
        full = [sys.executable, "-I", os.path.join(HERE, script), worktree]
        full += ["--all"] if args.all else ["--base", args.base]
        if name == "cpp-compiler":
            full += ["--compile-commands", args.compile_commands]
            for option, value in (("--from-tree", args.from_tree), ("--compiler", args.compiler),
                                  ("--build-root", args.build_root)):
                if value:
                    full += [option, value]
        return full

    def run(check):
        name, script, what = check
        if name not in only:
            return name, what, None, "", None
        if name == "cpp-compiler" and not (args.compile_commands and (args.compiler or args.build_root)):
            return name, what, None, "no --compile-commands with --compiler or --build-root given", None
        if name == "cpp-compiler" and args.all:
            return name, what, None, "not with --all (it compiles the branch's files)", None
        full = command(name, script)
        env = dict(os.environ, PYTHONDONTWRITEBYTECODE="1")
        result = subprocess.run(full, capture_output=True, text=True, env=env)
        return name, what, result.returncode, (result.stdout + result.stderr).rstrip(), full

    failed = 0
    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
        for name, what, status, output, full in pool.map(run, CHECKS):
            if status is None:
                if output:
                    print(f"skip  {name} ({output})")
                continue
            if status == 0:
                print(f"ok    {name} ({what})")
                continue
            warned = status == WARNED
            if status == 1 and name in WARN_ONLY:
                warned = True
            if warned:
                # Warnings only: shown with the command, not a failure.
                print(f"WARN  {name} ({what})")
                for line in output.splitlines():
                    print("      " + line)
                print("      repeat: " + shlex.join(full))
                continue
            failed += 1
            print(f"FAIL  {name} ({what})" + (": could not run" if status == 2 else ""))
            for line in output.splitlines():
                print("      " + line)
            print("      repeat: " + shlex.join(full))
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
