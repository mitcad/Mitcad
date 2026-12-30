# SPDX-License-Identifier: MIT
"""The folder the UI tests of the web browser component work in: the
browsing profile, MitCad's settings and the run's own files (mitcad#7595).

The browser and MitCad flush what they write there to the disk, and the build
tree, where the tests' output folders are, is shared by the hosts of a check:
with the shared disk busy, each write waited for it.

- work_folder(output, logs): a new folder in the test's own temporary
  folder (TMPDIR, tools/testrun/README.md "Temporary folders"), removed after
  the run; without a TMPDIR (a run by hand, Windows) in `output`. New for each
  run, so the profile holds no lock of another host's (mitcad#2876). At the
  end, however the run ended, `logs` (paths in it) and MitCad's session logs
  (tools/ui_own_folders.py) are copied to `output`, where the errors of a
  failed run name them.
- place(source, target): a large file of the build in that folder without a
  copy of it, as the temporary folder is in a node's memory.
"""
import contextlib
import os
from pathlib import Path
import shutil
import tempfile

from ui_own_folders import keep_session_logs


# Where these tests kept the browsing profile in their output folder before
# mitcad#7595: a build folder in use since then still has it.
EARLIER = ("profile", "with-tutorial")


@contextlib.contextmanager
def work_folder(output, logs):
    """The run's folder. What an earlier run left in `output` is removed
    first: the copies of `logs` and the EARLIER folders."""
    output = Path(output)
    output.mkdir(parents=True, exist_ok=True)
    for log in logs:
        (output / Path(log).name).unlink(missing_ok=True)
    for name in EARLIER:
        shutil.rmtree(output / name, ignore_errors=True)
    with tempfile.TemporaryDirectory(prefix="web-", dir=os.environ.get("TMPDIR") or output,
                                     ignore_cleanup_errors=True) as temporary:
        work = Path(temporary).resolve()
        try:
            yield work
        finally:
            for log in logs:
                if (work / log).is_file():
                    shutil.copyfile(work / log, output / Path(log).name)
            keep_session_logs(work, output)


def place(source, target):
    """`source` at `target`: a hard link, on another file system a symbolic
    one, and a copy only where neither can be made."""
    for way in (os.link, os.symlink, shutil.copy2):
        try:
            way(source, target)
            return
        except OSError:
            if way is shutil.copy2:
                raise
