#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""What the C++ links of a Ninja build folder cost, read from the build
itself (mitcad#2042): nothing is built or changed.

  tools/link-report.py <build folder>...

For each folder: how many programs and shared libraries its build.ninja
links, the time of each one's last link added up (.ninja_log), the slowest
of them, and the sizes: the programs the build makes now, the shared core and
the Rust archive, and programs of earlier builds that nothing links any more.
Run it on a build folder after a check, before and after a change of how the
programs are linked.
"""

import os
import re
import sys

LINK = re.compile(r"^build (\S+): CXX_(EXECUTABLE|SHARED_LIBRARY|MODULE_LIBRARY)_LINKER")
PROGRAM_FOLDERS = ("app", "browser-component", "core", "geometry", "tools")
LARGE = 5_000_000


def linked(build):
    """The programs and shared libraries build.ninja links."""
    with open(os.path.join(build, "build.ninja"), encoding="utf-8", errors="replace") as f:
        return {m.group(1) for m in map(LINK.match, f) if m}


def link_seconds(build, outputs):
    """The seconds of each output's last link."""
    seconds = {}
    with open(os.path.join(build, ".ninja_log"), encoding="utf-8", errors="replace") as f:
        for line in f:
            fields = line.rstrip("\n").split("\t")
            if len(fields) >= 5 and fields[3] in outputs:
                seconds[fields[3]] = (int(fields[1]) - int(fields[0])) / 1000
    return seconds


def large_programs(build):
    """{path in the build folder: bytes} of the executables over 5 MB, the
    crates' own builds left out."""
    found = {}
    for folder in PROGRAM_FOLDERS:
        for current, dirs, names in os.walk(os.path.join(build, folder)):
            dirs[:] = [d for d in dirs if d not in ("cargo-test", "CMakeFiles")]
            for name in names:
                path = os.path.join(current, name)
                if os.path.islink(path) or not os.access(path, os.X_OK):
                    continue
                size = os.path.getsize(path)
                if size > LARGE:
                    found[os.path.relpath(path, build)] = size
    return found


def size_of(build, path):
    try:
        return f"{os.path.getsize(os.path.join(build, path)) / 1e6:.0f} MB"
    except OSError:
        return "none"


def report(build):
    outputs = linked(build)
    seconds = link_seconds(build, outputs)
    programs = large_programs(build)
    current = {p: s for p, s in programs.items() if p in outputs}
    old = {p: s for p, s in programs.items() if p not in outputs}
    print(f"== {build}")
    print(f"links: {len(outputs)}, {sum(seconds.values()):.0f} s added up (each one's last)")
    for path, value in sorted(seconds.items(), key=lambda item: -item[1])[:10]:
        print(f"  {value:6.1f} s  {path}")
    print(f"programs over 5 MB: {len(current)}, {sum(current.values()) / 1e9:.1f} GB")
    print(f"left by earlier builds, over 5 MB: {len(old)}, {sum(old.values()) / 1e9:.1f} GB")
    print(f"shared core: {size_of(build, 'core/libmitcad-core.so')}; "
          f"Rust archive: {size_of(build, 'core/libmitcad_ffi.a')}; "
          f"mitcad-cli: {size_of(build, 'tools/cli/mitcad-cli')}")


def main():
    if len(sys.argv) < 2 or sys.argv[1].startswith("-"):
        print(__doc__.strip())
        return 0 if sys.argv[1:] in (["-h"], ["--help"]) else 2
    for build in sys.argv[1:]:
        report(build)
    return 0


if __name__ == "__main__":
    sys.exit(main())
