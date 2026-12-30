#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Every light check of tools/light-checks on a worktree, in one command (mitcad#5410).

  run-all.sh WORKTREE [--base REF] [--only NAME,...] [--all]
      [--compile-commands FILE [--from-tree DIR] (--compiler CMD | --build-root DIR)]
  run-all.sh WORKTREE --merged [--head REV] [--base REF]

Runs the checks beside this script, three at a time (--jobs), the long ones
first, and at the lowest priority, on the branch's changed
files against --base (origin/dev), or with --all on the whole tree, and
prints its own command line, then one line per check (`ok`, `FAIL` with
the check's findings and the command that repeats it, `WARN` the same for
a check whose findings are warnings, or `skip` with why), in a fixed
order. The C++ check with another compiler (cpp-compiler) runs only when
a compiler and a compile_commands.json are given; the others
need nothing but the worktree, python3 and git. Exit 0 when no check
failed, 1 when one did, 2 on a usage error; a WARN is no failure. A check
that read nothing, as each of its parts was skipped, prints `NONE` instead
of `ok`; it stops no branch.

With --merged, what a bundle's merge calls after its last merge: the slip
checks alone (mitcad#6777), on the commit --head (HEAD) as git has it, each
finding with the branches that brought it. It only tells: exit 0, or 4 when
one of them read nothing, so that nobody takes the tree for looked at.

MITCAD_LIGHT_CHECK_TIMES names a file that gets a line per check that ran:
its name, its seconds by the clock and its CPU seconds.
"""

import argparse
import concurrent.futures
import os
import re
import shlex
import subprocess
import sys
import time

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
    ("log-names", "log-names.py", "log lines that name a design, project or file without the reports' mark"),
    ("crate-reads", "crate-reads.py", "files outside core/ that a crate's tests open undeclared"),
    ("geometry-test-headers", "geometry-test-headers.py", "the geometry tests' shared headers: no umbrella, a core without MitCad"),
    ("rust-slips", "rust-slips.py", "Rust that would not compile: paths, fields, calls, names"),
    ("cpp-slips", "cpp-slips.py", "C++ that would not compile or link: names twice, calls, headers"),
    ("name-slips", "name-slips.py", "tests and table keys of one name, properties of no test"),
    ("unit-spaces", "unit-spaces.py", "tests that expect a plain space before a unit shown with U+00A0"),
    ("unnamed-modules", "unnamed-modules.py", "Rust files below a crate's src/ that no module names"),
    ("test-kernels", "test-kernels.py", "geometry kernels of a test's own beside the mock kernel"),
    ("query-commands", "query-commands.py", "queries of the model API that run a command"),
    ("model-layers", "model-layers.py", "CAM's commands above the model, and nothing of the model over them"),
    ("ui-work-folders", "ui-work-folders.py", "work folders that UI tests make in the build folder"),
    ("ui-layout-passes", "ui-layout-passes.py", "UI tests that read what more than one layout's pass left"),
]

# Runs a check and writes the CPU seconds of it and what it started as the
# last line of the error output.
TIMED = """import resource, subprocess, sys
status = subprocess.call(sys.argv[1:])
used = resource.getrusage(resource.RUSAGE_CHILDREN)
sys.stdout.flush()
print(f"\\n{used.ru_utime + used.ru_stime:.1f}", file=sys.stderr)
sys.exit(status if status >= 0 else 128 - status)"""

# What a merged tree is read with.
MERGED = ("rust-slips", "cpp-slips", "name-slips", "unit-spaces")

# The longest checks, started first, so that none of them runs alone at the end.
LONG = ("rust-slips", "cpp-slips", "test-links", "ribbon-width", "ribbon-labels", "reference-lint")

# A check's exit status with warnings only (lclib.WARNED).
WARNED = 3

# A check's exit status when it read nothing (lclib.NOTHING), and with
# --merged this script's.
NOTHING = 4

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
    parser.add_argument("--merged", action="store_true", help="a merged tree: the slip checks on --head")
    parser.add_argument("--head", default="HEAD", help="with --merged: the merged commit")
    parser.add_argument("--jobs", type=int, default=3, help="checks side by side (3)")
    args = parser.parse_args()
    if args.merged and args.all:
        parser.error("--merged reads what the merges brought, not --all")
    names = [name for name, _, _ in CHECKS]
    only = args.only.split(",") if args.only else list(MERGED) if args.merged else names
    unknown = [name for name in only if name not in (MERGED if args.merged else names)]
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
        if args.merged:
            full += ["--merged", "--head", args.head]
        if name == "cpp-compiler":
            full += ["--compile-commands", args.compile_commands]
            for option, value in (("--from-tree", args.from_tree), ("--compiler", args.compiler),
                                  ("--build-root", args.build_root)):
                if value:
                    full += [option, value]
        return full

    times = os.environ.get("MITCAD_LIGHT_CHECK_TIMES")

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
        # Its own CPU seconds, git's with them: python prints them last.
        started = time.monotonic()
        result = subprocess.run([sys.executable, "-I", "-c", TIMED, *full] if times else full,
                                capture_output=True, text=True, env=env)
        if times and "\n" in result.stderr:
            rest, _, last = result.stderr.rstrip("\n").rpartition("\n")
            result.stderr = rest
            with open(times, "a", encoding="utf-8") as handle:
                handle.write(f"{name} {time.monotonic() - started:.1f} {last}\n")
        return name, what, result.returncode, (result.stdout + result.stderr).rstrip(), full

    if hasattr(os, "nice"):
        os.nice(19)                     # many worktrees' checks run beside a build
    failed = unread = 0
    with concurrent.futures.ThreadPoolExecutor(max_workers=max(1, args.jobs)) as pool:
        order = sorted(CHECKS, key=lambda check: LONG.index(check[0]) if check[0] in LONG else len(LONG))
        runs = {check[0]: pool.submit(run, check) for check in order}
        for check in CHECKS:
            name, what, status, output, full = runs[check[0]].result()
            if status is None:
                if output:
                    print(f"skip  {name} ({output})")
                continue
            if status == 0:
                print(f"ok    {name} ({what})")
                for line in output.splitlines():
                    if re.match(r"[\w-]+: (?:[A-Z] )?skipped: ", line):
                        print("      " + line)      # a part that did not run
                continue
            if status == NOTHING:
                unread += 1
                print(f"NONE  {name} ({what}): nothing was read")
                for line in output.splitlines():
                    print("      " + line)
                print("      repeat: " + shlex.join(full))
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
    if args.merged and unread and not failed:
        return NOTHING
    return 1 if failed else 0


if __name__ == "__main__":
    sys.exit(main())
