# SPDX-License-Identifier: MIT
"""Whether a helper process of the web browser component (its pages', GPU,
network and utility processes, mitcad-webbrowser-helper) ended on a signal
in a UI test's run (mitcad#6810). MitCad goes on without a helper and ends
with exit code 0, so its own end does not tell.

- signal_ends(text): the lines of the run's log that say so. The helpers
  write into it too: the C library's word on an abort, Chromium's on a
  signal and on the GPU process's end, and the module's on a page's process
  (CefView.cpp, OnRenderProcessTerminated).
- core_dumps(since, folders): on Linux, the core dumps of helpers that
  carry the test's tag (MITCAD_TEST_CORE_TAG, tools/testrun/src/crash.rs),
  which also find a helper that wrote nothing, for one a segmentation
  fault. Only where the system keeps them: apport's folder or a plain
  core_pattern, and a test the test runner tagged.
- check(...): an error that names what was found.
- failure(code, text): MitCad's own end in words when its run failed: its
  exit code, a signal by its name, and the driver's failed steps
  (mitcad#8078).

SIGTERM is how the browser itself ends its GPU process at the quit, so it
does not count there.
"""
import mmap
import os
from pathlib import Path
import re
import signal
import sys
import time

HELPER = "mitcad-webbrowser-helper"
TAG = "MITCAD_TEST_CORE_TAG"
APPORT = "/var/lib/apport/coredump"
SIGTERM = 15
# How long a dump still being written is waited for, in seconds.
SETTLE = 20

SIGNAL_LINES = re.compile(
    # The C library: "*** stack smashing detected ***: terminated".
    r"^\*\*\* .+ \*\*\*: terminated"
    # Its heap checks and the C++ library's end.
    r"|^(?:free|malloc|realloc|munmap_chunk)\(\): |^double free or corruption|^corrupted (?:size|double-linked)"
    r"|^terminate called "
    # Chromium's own handler.
    r"|^Received signal \d+"
    r"|^Component browser: a page's process ended on a signal ")
GPU_END = re.compile(r"GPU process exited unexpectedly: exit_code=(\d+)")


def failure(code, text):
    """What went wrong in a run of the test driver that ended with exit code
    `code` and the log `text`, or "" when it came to its quit with exit
    code 0 and no failed step."""
    failed = [line for line in text.splitlines() if line.startswith("TestDriver: FAIL")]
    quit_reached = "TestDriver: quit" in text
    if not code and not failed and quit_reached:
        return ""
    words = "MitCad ended with exit code %d" % code
    if code < 0:
        try:
            words = "MitCad ended on the signal " + signal.Signals(-code).name
        except ValueError:
            words = "MitCad ended on the signal %d" % -code
    # The driver ends a run at its first failed step, so its quit is not
    # missed there.
    return "; ".join([words, *(failed or ["no failed step" if quit_reached else "the driver did not reach its quit"])])


def signal_ends(text, windows=os.name == "nt"):
    """The lines of a run's log that name a helper's end on a signal."""
    found = []
    for line in text.splitlines():
        gpu = GPU_END.search(line)
        # The GPU process's code is its wait status: the signal in the low
        # seven bits, 0 for an exit of its own. Windows has no signals.
        if SIGNAL_LINES.search(line) or (gpu and not windows and int(gpu.group(1)) & 0x7F not in (0, SIGTERM)):
            found.append(line)
    return found


def dump_places(pattern, folders):
    """The folders a core_pattern's dumps go to and the start of their names
    (`folders` for a relative one), or None where they cannot be read."""
    pattern = pattern.strip()
    if pattern.startswith("|"):
        return ([os.environ.get("APPORT_COREDUMP_DIR", APPORT)], "core.") if "apport" in pattern else None
    if not pattern:
        return None
    folder, name = os.path.split(pattern)
    return [folder] if pattern.startswith("/") else folders, name.split("%")[0] or "core"


def settled(path):
    """Waits until a dump has stopped growing: its writer may still be at it."""
    deadline = time.monotonic() + SETTLE
    size = -1
    while size != path.stat().st_size and time.monotonic() < deadline:
        size = path.stat().st_size
        time.sleep(0.3)


def core_dumps(since, folders=(), pattern=None):
    """The dumps of helpers with this test's tag written since `since` (the
    time of the run's start)."""
    tag = os.environ.get(TAG)
    if not tag:
        return []
    if pattern is None:
        try:
            pattern = Path("/proc/sys/kernel/core_pattern").read_text(encoding="utf-8")
        except OSError:
            return []
    places = dump_places(pattern, folders)
    if places is None:
        return []
    needle = ("%s=%s\0" % (TAG, tag)).encode()
    found = []
    for folder in dict.fromkeys(places[0]):
        try:
            paths = sorted(path for path in Path(folder).iterdir() if path.name.startswith(places[1]))
        except OSError:
            continue
        for path in paths:
            try:
                # A file system's times may be coarse; the tag tells whose it is.
                if not path.is_file() or path.stat().st_mtime < since - 2:
                    continue
                # apport names the program in the file's name; read no other's.
                if "apport" in pattern and HELPER not in path.name:
                    continue
                settled(path)
                with path.open("rb") as file, mmap.mmap(file.fileno(), 0, access=mmap.ACCESS_READ) as dump:
                    if dump.find(needle) >= 0 and dump.find(HELPER.encode()) >= 0:
                        found.append(str(path))
            except (OSError, ValueError):
                continue  # gone meanwhile, another user's or empty
    return found


def check(text, since, log_path, cwd=None):
    """An error when a helper of the run with the log `text`, started at
    `since` in the folder `cwd` (this process's when None), ended on a
    signal."""
    ends = signal_ends(text)
    if sys.platform == "linux":
        folders = [str(cwd or os.getcwd())]
        if os.environ.get("MITCAD_TEST_CORE_DIR"):
            folders.append(os.environ["MITCAD_TEST_CORE_DIR"])
        ends += ["core dump " + path for path in core_dumps(since, folders)]
    if ends:
        raise RuntimeError("a helper process of the web browser ended on a signal: %s (%s)"
                           % ("; ".join(ends), log_path))
