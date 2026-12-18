#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/DesignFileLock.cpp app/files/DesignFileWatch.cpp app/files/DesignOwner.cpp
# check-all sources: app/files/DiskChange.cpp app/files/FileWorker.hpp app/files/LinkWatcher.cpp
# check-all sources: app/files/LockController.cpp app/files/MainWindowLocks.cpp app/files/MainWindowFileWatch.cpp
# check-all sources: app/files/MainWindowAutosave.cpp app/files/Autosave.cpp app/MainWindow.cpp
# check-all sources: app/view/ViewController.cpp app/framework/AppSettings.cpp app/framework/TestDriverFiles.cpp tools/cli
# check-all sources: tools/ui-scripts/design-file-lock.json tools/ui-scripts/design-file-changed.mitcad-ui
# check-all sources: tools/ui-scripts/design-file-lock-first.mitcad-ui tools/ui-scripts/design-file-lock-second.mitcad-ui
# check-all sources: tools/ui-scripts/design-file-lock-left.mitcad-ui
# A design outside projects that another MitCad edits or changes
# (mitcad#5170, GitHub mitcad/Mitcad#1660) in the Qt frontend: the shared
# input scripts of tools/ui-design-file-lock-test.sh, the same runs. The
# file changed outside the window (with the lock on and off), two MitCads
# on one design, a killed one's lock, another computer's, and the setting.
# Usage: tools/ui-macos-design-file-lock-test.sh <app> <mitcad-cli> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-design-file-lock-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=300
first_pid=""
# The first of the two MitCads is this script's own to end.
stop_first() {
  if [ -n "$first_pid" ]; then
    kill -TERM "$first_pid" 2> /dev/null || true
    wait "$first_pid" 2> /dev/null || true
    first_pid=""
  fi
}
trap 'stop_first; ui_cleanup' EXIT
work=$UI_OUT/files
rm -rf -- "${work:?}"
mkdir -p "$work"

# fixtures <folder>: part.mitcad (Span 20 mm), what the other MitCad saves
# and what the scripts copy.
fixtures() {
  mkdir -p "$1"
  "$cli" run "$here/ui-scripts/design-file-lock.json" --save "$1/part.mitcad" >> "$UI_OUT/setup.log" 2>&1 ||
    { cat "$UI_OUT/setup.log" >&2; exit 1; }
  local span
  for span in 40 60; do
    sed "s/\"20 mm\"/\"$span mm\"/" "$here/ui-scripts/design-file-lock.json" > "$work/outside-$span.json"
    "$cli" run "$work/outside-$span.json" --save "$1/outside-$span.mitcad" >> "$UI_OUT/setup.log" 2>&1 ||
      { cat "$UI_OUT/setup.log" >&2; exit 1; }
  done
  echo seed > "$1/seed"
  cat > "$1/other-owner.json" <<'JSON'
{"format": "mitcad-design-lock", "version": 1, "session": "0d9c8a5e-6a1f-4a57-9a55-0f6f5f0a5170",
 "name": "Sam", "login": "sam", "computer": "OFFICE-PC", "machine": "00000000feedf00d", "boot": "", "pid_space": "",
 "pid": 4242, "pid_started": "1", "application_version": "0.0.0",
 "since": "2026-01-05T08:00:00Z", "active": "2026-01-05T08:30:00Z"}
JSON
}

# run <name> <script> <folder> <end>: the app on the folder's part.mitcad
# with a shared script, whose last line in the log is <end>.
run() {
  MITCAD_TEST_WORK=$3 MITCAD_TEST_INPUT=$here/ui-scripts/$2.mitcad-ui MITCAD_TEST_STEP_MS=100 \
    ui_run_app "$1" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome=floating --open "$3/part.mitcad"
  ui_expect_log "^TestDriver: $4" "$1: the script ran to its end"
  ui_expect_no_log 'TestDriver: FAIL' "$1: no failed assertion"
}

for locks in 1 0; do
  export MITCAD_DESIGN_LOCKS=$locks MITCAD_TEST_LOCK_FILES=$locks
  fixtures "$work/changed-$locks"
  run "changed-outside-lock-$locks" design-file-changed "$work/changed-$locks" done
  ui_expect_log '^Save conflict: cancelled$' 'Cancel writes nothing'
  ui_expect_log '^Save conflict: save as$' 'Save As… writes another file'
  ui_expect_log '^Save conflict: overwrite$' 'Overwrite writes the design'
done

# Two MitCads on one design, the GUI lock held over both.
export MITCAD_DESIGN_LOCKS=1
two=$work/two
fixtures "$two"
first_log=$UI_OUT/lock-first.log
ui_gui_lock || exit 1
MITCAD_TEST_WORK=$two MITCAD_TEST_INPUT=$here/ui-scripts/design-file-lock-first.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  "$UI_APP" -ApplePersistenceIgnoreState YES --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome=floating \
  --open "$two/part.mitcad" > "$first_log" 2>&1 &
first_pid=$!
ticks=0
while [ ! -e "$two/first-ready" ] && kill -0 "$first_pid" 2> /dev/null && [ "$ticks" -lt 600 ]; do
  sleep 0.2
  ticks=$((ticks + 1))
done
if [ ! -e "$two/first-ready" ]; then
  # A session without a desktop is skipped as ui_run_app skips it.
  UI_LOG_FILE=$first_log
  UI_EXIT=1
  ui_gui_unavailable && [ "${MITCAD_UI_REQUIRE_GUI:-0}" != 1 ] && exit 77
  ui_fail 'the first MitCad did not take the lock'
  ui_log_tail
  exit 1
fi
if grep -q '"format": "mitcad-design-lock"' "$two/.part.mitcad.mitcad-lock"; then
  ui_pass 'the owner file is beside the design'
else
  ui_fail 'no owner file beside the design'
fi
run lock-second design-file-lock-second "$two" kill
first_status=0
ticks=0
while kill -0 "$first_pid" 2> /dev/null && [ "$ticks" -lt 300 ]; do
  sleep 0.2
  ticks=$((ticks + 1))
done
if kill -0 "$first_pid" 2> /dev/null; then
  ui_fail 'the first MitCad did not end'
  stop_first
else
  wait "$first_pid" || first_status=$?
  first_pid=""
fi
ui_gui_unlock
UI_LOG_FILE=$first_log
[ "$first_status" = 0 ] || { ui_fail "the first MitCad: exit code $first_status"; ui_log_tail; }
ui_expect_log '^TestDriver: done' 'lock-first: the script ran to its end'
ui_expect_no_log 'TestDriver: FAIL' 'lock-first: no failed assertion'
ui_expect_log '^Edit lock lost: the unsaved changes of part[.]mitcad stay$' 'taken over, the first one keeps its changes'
if [ -e "$two/.part.mitcad.mitcad-lock" ]; then
  ui_pass "the killed MitCad's owner file is left"
else
  ui_fail "the killed MitCad's owner file is gone"
fi

run lock-left design-file-lock-left "$two" done
if [ -e "$two/.part.mitcad.mitcad-lock" ]; then
  ui_fail 'quitting left the owner file'
else
  ui_pass 'quitting removed the owner file'
fi
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt lock and Save check of a design outside projects'
