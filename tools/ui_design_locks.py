# SPDX-License-Identifier: MIT
"""A UI test's own folder under the build, free of an earlier run's design locks.

MitCad writes a lock file beside each design it has open
(`.<design file>.mitcad-lock`, ownerFilePath in app/files/DesignOwner.cpp)
and removes it when the design closes. A run that was stopped while its
design was open leaves the file behind; when the next run cannot tell that
its writer is gone (another process id namespace, a reused process id), it
finds the design open elsewhere and the test fails (mitcad#6030). A test
that opens a design at a fixed path in its folder under the build calls
`fresh_folder` before it opens the design, so the folder holds no lock of an
earlier run. The same is done for the Windows UI tests by Ui-Init
(tools/ui-windows-lib.ps1), for the macOS ones by ui_init
(tools/ui-macos-lib.sh) and for a Linux shell test by ui_clear_design_locks
(tools/ui-test-lib.sh).
"""
from datetime import datetime, timezone
import getpass
import json
from pathlib import Path
import socket

LOCK_PATTERN = "*.mitcad-lock"


def lock_path(design):
    """The design's lock file: .<file name>.mitcad-lock beside it."""
    design = Path(design)
    return design.with_name("." + design.name + ".mitcad-lock")


def leave_stopped_run_lock(design):
    """Writes the lock a MitCad stopped while the design was open leaves, as
    one in another process id namespace (a check slot's earlier run): the
    application cannot tell that its writer is gone and finds the design open
    elsewhere (ownerRuns in app/files/DesignOwner.cpp). A test writes it
    before fresh_folder, so that every run is one after a stopped run."""
    try:
        login = getpass.getuser()
    except (KeyError, OSError):
        login = "tester"
    since = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
    record = {"format": "mitcad-design-lock", "version": 1, "session": "{stopped-run}",
              "name": "Stopped run", "login": login, "computer": socket.gethostname(),
              "machine": "", "boot": "", "pid_space": "pid:[stopped-run]", "pid": 1,
              "pid_started": "0", "application_version": "", "since": since, "active": since}
    path = lock_path(design)
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(record, indent=4), encoding="utf-8")
    return path


def clear_design_locks(folder):
    """Removes the design lock files anywhere under the folder; returns their paths."""
    folder = Path(folder)
    removed = []
    if not folder.is_dir():
        return removed
    for lock in sorted(folder.rglob(LOCK_PATTERN)):
        if lock.is_file() or lock.is_symlink():
            lock.unlink()
            removed.append(lock)
    return removed


def fresh_folder(folder):
    """The test's folder made and free of an earlier run's design locks."""
    folder = Path(folder)
    folder.mkdir(parents=True, exist_ok=True)
    for lock in clear_design_locks(folder):
        print("An earlier run's design lock removed: " + str(lock))
    return folder
