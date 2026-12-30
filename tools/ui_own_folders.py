# SPDX-License-Identifier: MIT
"""A Python UI test's own session logs and component libraries (mitcad#7812).

The application writes a session log at every start and keeps the last 10 in
the folder (SessionLog::prune, app/framework/SessionLog.cpp). A test that
starts it without a folder of its own writes into the data folder of whoever
runs the tests, where every check then removes the oldest logs of that
person's own sessions, and it reads their component libraries.

- own_folders(environment, work, output): the libraries in `work`, the run's
  folder that is removed after it, and the session logs in `output`, the
  test's folder that stays, where the last runs' logs can be read.
- keep_session_logs(work, output): for a test whose files are all in a
  folder that is removed after the run: its session logs copied to `output`,
  in place of an earlier run's.

The shell tests have the same from tools/ui-test-lib.sh (XDG_DATA_HOME),
tools/ui-macos-lib.sh, tools/ui-windows-lib.ps1 and
tools/ui-windows-shots-lib.ps1.
"""
from pathlib import Path
import shutil

SESSION_LOGS = "session-logs"


def own_folders(environment, work, output):
    environment["MITCAD_LIBRARIES_DIR"] = str(Path(work) / "libraries")
    environment["MITCAD_DEBUG_LOG_DIR"] = str(Path(output) / SESSION_LOGS)


def keep_session_logs(work, output):
    kept = Path(output) / SESSION_LOGS
    shutil.rmtree(kept, ignore_errors=True)
    logs = sorted((Path(work) / SESSION_LOGS).glob("*.log"))
    if logs:
        kept.mkdir(parents=True, exist_ok=True)
    for log in logs:
        shutil.copyfile(log, kept / log.name)
