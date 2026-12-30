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
# (mitcad#5170, GitHub mitcad/Mitcad#1660), with the shared input scripts in
# tools/ui-scripts (their heads say what each step checks; also run by
# tools/ui-macos-design-file-lock-test.sh):
#   1. design-file-changed, with the lock of designs outside projects on and
#      then off: the file changed outside the window is told once, Save asks
#      before it writes over it (Cancel, Save As…, Overwrite), and a save
#      with the file unchanged asks nothing.
#   2. design-file-lock-first and -second, two MitCads on one design: the
#      second opens read-only, Take Over makes the first read-only with its
#      changes kept, closing removes the owner file; the second is killed.
#   3. design-file-lock-left: the killed one's lock is free; another
#      computer's owner file; the setting off and on.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-design-file-lock-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-design-file-lock.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50

# fixtures <folder>: part.mitcad (Span 20 mm), what the other MitCad saves
# and what the scripts copy.
fixtures() {
  mkdir -p "$1"
  "$cli" run "$here/ui-scripts/design-file-lock.json" --save "$1/part.mitcad" || exit 1
  local span
  for span in 40 60; do
    sed "s/\"20 mm\"/\"$span mm\"/" "$here/ui-scripts/design-file-lock.json" > "$work/outside-$span.json"
    "$cli" run "$work/outside-$span.json" --save "$1/outside-$span.mitcad" || exit 1
  done
  echo seed > "$1/seed"
  cat > "$1/other-owner.json" <<'JSON'
{"format": "mitcad-design-lock", "version": 1, "session": "0d9c8a5e-6a1f-4a57-9a55-0f6f5f0a5170",
 "name": "Sam", "login": "sam", "computer": "OFFICE-PC", "machine": "00000000feedf00d", "boot": "", "pid_space": "",
 "pid": 4242, "pid_started": "1", "application_version": "0.0.0",
 "since": "2026-01-05T08:00:00Z", "active": "2026-01-05T08:30:00Z"}
JSON
}

# start <script> <folder>: the app on the folder's part.mitcad with a shared
# script, in the current instance.
start() {
  export MITCAD_TEST_WORK=$2 MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome=floating --open "$2/part.mitcad"
}

# finish <what> <end>: waits for the current instance's script to end (its
# last line in the log).
finish() {
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$1: MitCad failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log "TestDriver: $2" "$1"
}

ui_start_display

for locks in 1 0; do
  echo "--- The file changed outside the window, the lock $([ "$locks" = 1 ] && echo on || echo off)"
  export MITCAD_DESIGN_LOCKS=$locks MITCAD_TEST_LOCK_FILES=$locks
  fixtures "$work/changed-$locks"
  start design-file-changed "$work/changed-$locks"
  finish "a change outside is told and Save asks, the lock $([ "$locks" = 1 ] && echo on || echo off)" done
done

echo "--- Two MitCads on one design"
export MITCAD_DESIGN_LOCKS=1
two=$work/two
fixtures "$two"
ui_instance first
start design-file-lock-first "$two"
for _ in $(seq 1 600); do
  [ -e "$two/first-ready" ] && break
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done
[ -e "$two/first-ready" ] || { cat "$UI_LOG" >&2; ui_fail "the first MitCad did not take the lock"; exit 1; }
grep -q '"format": "mitcad-design-lock"' "$two/.part.mitcad.mitcad-lock" || { ui_fail "no owner file"; exit 1; }
first_runner=$UI_RUNNER
first_log=$UI_LOG
ui_instance second
start design-file-lock-second "$two"
finish "the second MitCad opens read-only and takes the design over" kill
[ -e "$two/.part.mitcad.mitcad-lock" ] || { ui_fail "the killed MitCad's owner file is gone"; exit 1; }
# The first one ends by itself soon after (not through ui_instance, which
# talks to its window).
for _ in $(seq 1 300); do
  kill -0 "$first_runner" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$first_runner" 2> /dev/null && { cat "$first_log" >&2; ui_fail "the first MitCad did not end"; exit 1; }
wait "$first_runner" && grep -q '^TestDriver: done' "$first_log" ||
  { cat "$first_log" >&2; ui_fail "the first MitCad's script failed"; exit 1; }
echo "ok   the first one turned read-only and kept its changes as a copy"
[ -e "$two/.part.mitcad.mitcad-lock" ] || { ui_fail "the first MitCad removed the second one's owner file"; exit 1; }

echo "--- A lock left behind, another computer's, the setting"
ui_instance left
# As on native Wayland with NVIDIA's EGL (mitcad#4344): the process ends
# without the application object's teardown, the owner file gone all the same.
export MITCAD_TEST_KEEP_DOCUMENT_WINDOWS=1
start design-file-lock-left "$two"
finish "a killed MitCad's lock is free, another computer's is asked about" done
[ ! -e "$two/.part.mitcad.mitcad-lock" ] || { ui_fail "quitting left the owner file"; exit 1; }
echo "ok   quitting removed the owner file"
ui_finish 'UI lock of a design outside projects'
