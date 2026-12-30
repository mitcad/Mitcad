#!/usr/bin/env python3
# SPDX-License-Identifier: MIT
"""Starts a program after reading it into memory in one pass (mitcad#7811).

    start-read-in.py PROGRAM [ARGUMENT...]

A program's pages are read as it first touches them. ZFS has no read-ahead
for them (its `read_ahead_kb` is 0, other file systems have 128 kB or more):
each page of 4 kB is a wait of its own, in the order in which the program
runs. A development build of MitCad loads some 550 MB, and the first start
after its link, when the program is no longer or not yet in this machine's
memory (it was linked on another machine), then took up to 29 s with 2 s of
processor time.

So on ZFS the part of the file that the program loads (its ELF LOAD
segments; the debug information behind them is left alone) is read into the
page cache from its start to its end, which ZFS notices and reads ahead of.
What is there already is only looked up. Elsewhere, and for a file that is
no 64-bit ELF program, nothing is read. Then this process becomes the
program (exec): the same process, environment and exit status. Linux only.
"""

import mmap
import os
import struct
import sys
import time

# One window of the file mapped at a time, so that this process never holds
# the whole program.
WINDOW = 32 << 20
PT_LOAD = 1


def file_system(path):
    """The type of the file system that holds `path` (/proc/self/mountinfo), or ""."""
    device = os.stat(path).st_dev
    wanted = f"{os.major(device)}:{os.minor(device)}"
    with open("/proc/self/mountinfo", encoding="utf-8", errors="replace") as mounts:
        for line in mounts:
            mount, _, source = line.partition(" - ")
            if mount.split()[2] == wanted:
                return source.split()[0]
    return ""


def loaded_bytes(file):
    """How far into the ELF file its LOAD segments reach; 0 for another file."""
    header = file.read(64)
    # 64-bit, little-endian.
    if len(header) < 64 or header[:6] != b"\x7fELF\x02\x01":
        return 0
    table = struct.unpack_from("<Q", header, 32)[0]
    size, count = struct.unpack_from("<HH", header, 54)
    end = 0
    for index in range(count):
        file.seek(table + index * size)
        entry = file.read(56)
        kind, _, offset, _, _, length = struct.unpack_from("<IIQQQQ", entry)
        if kind == PT_LOAD:
            end = max(end, offset + length)
    return min(end, os.fstat(file.fileno()).st_size)


def read_in(path):
    """Reads the loaded part of the program into the page cache; its bytes."""
    with open(path, "rb") as file:
        end = loaded_bytes(file)
        for start in range(0, end, WINDOW):
            # MAP_POPULATE: the kernel reads the window's pages in order.
            mmap.mmap(file.fileno(), min(WINDOW, end - start), flags=mmap.MAP_SHARED | mmap.MAP_POPULATE,
                      prot=mmap.PROT_READ, offset=start).close()
    return end


def main():
    if len(sys.argv) < 2:
        sys.exit(__doc__)
    program = sys.argv[1]
    try:
        if file_system(program) == "zfs":
            began = time.monotonic()
            read = read_in(program)
            print(f"read in: {read / 1e6:.0f} MB of the program in {time.monotonic() - began:.1f} s", flush=True)
    except (OSError, ValueError, struct.error) as error:
        # The program starts all the same, only later.
        print(f"read in: not done: {error}", flush=True)
    os.execv(program, sys.argv[1:])


if __name__ == "__main__":
    main()
