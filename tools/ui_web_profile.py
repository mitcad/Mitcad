# SPDX-License-Identifier: MIT
"""The browsing profile of a UI test that starts the web browser component
(MITCAD_WEB_PROFILE_DIR), made fresh for each run (mitcad#2876).

Tests keep the profile in their folder in the build tree, which the test
cluster's hosts share, unless they work in their temporary folder
(tools/ui_web_work.py, mitcad#7595). Chromium's SingletonLock names the
host and the process that holds the profile: a run on one host left it
behind, and the next run on another host found the profile "in use by
another Chromium process on another computer" and was refused it, since
Chromium cannot check a process on another computer. On one machine the
stale lock went unseen: Chromium finds a dead process of its own host and
takes its lock over.

- fresh(profile): the profile with all an earlier run left in it removed,
  at the start of a test's run (its prepare step).
- drop_locks(profile): only Chromium's Singleton* files removed, the rest
  kept, before each start of the application (the tests' environment_for
  helpers): a test whose sessions share data in the profile (the WebGL
  test's GPU marker) keeps it, and a lock left by a session that ended or
  by a run elsewhere is gone.
"""
import os
from pathlib import Path
import shutil


def drop_locks(profile):
    """Chromium's Singleton* files (SingletonLock, SingletonSocket,
    SingletonCookie) removed from `profile`, the rest of it kept. They are
    symbolic links whose targets need not exist here (the lock's names a
    host and a process), so the folder's entries are listed rather than
    tested with exists()."""
    profile = Path(profile)
    if not profile.is_dir():
        return
    with os.scandir(profile) as entries:
        names = [entry.name for entry in entries if entry.name.startswith("Singleton")]
    for name in names:
        try:
            os.unlink(profile / name)
        except FileNotFoundError:
            pass


def fresh(profile):
    """`profile` removed with everything an earlier run left in it; the
    application makes it again when the browser starts. Whatever could not be
    removed keeps no lock of Chromium's."""
    profile = Path(profile)
    shutil.rmtree(profile, ignore_errors=True)
    drop_locks(profile)
    return profile
