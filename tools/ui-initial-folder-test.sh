#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files app/MainWindow.cpp app/view/ViewController.cpp app/view/ViewSnapshot.cpp
# check-all sources: app/view/TurntableExport.cpp app/drawings/DrawingWorkspace.cpp app/framework/AppSettings.cpp
# check-all sources: app/framework/DialogFolders.cpp app/framework/InitialFolder.cpp app/framework/TestDriver.cpp
# check-all sources: tools/cli tools/ui-scripts/initial-folder.mitcad-ui
# check-all sources: tools/ui-scripts/initial-folder-reopened.mitcad-ui tools/ui-scripts/drafting-dxf-export.json
# Preferences › Files and Saving › Follow the initial folder (mitcad#7912), as
# reported: a design saved in one folder, exported to another, a file of a
# third opened in another tab. Off, Save As and Export start where their
# dialogs were last; on, in the folder of the design's first save, also after
# the design was saved and exported elsewhere and MitCad started again. The
# driver scripts tools/ui-scripts/initial-folder.mitcad-ui and
# initial-folder-reopened.mitcad-ui say what each step checks.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-initial-folder-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-initial-folder.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/first" "$work/exports" "$work/others" "$work/second" "$work/copies"
# No projects: Save As starts at This computer.
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"
"$CLI" run "$here/ui-scripts/drafting-dxf-export.json" --save "$work/others/plate.mitcad" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail "plate.mitcad"
}

# The driver's pacing (mitcad#5990).
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
ui_start_display

# steps script description [start options...]: one start driven by the script.
steps() {
  local script=$1 what=$2
  shift 2
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.1
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$what: the driver timed out"
  wait "$UI_RUNNER" || { tail -n 60 "$UI_LOG" >&2; ui_fail "$what: the driver failed"; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$what"
}

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  steps initial-folder "$layout: Save As and Export start in the design's first folder" "--chrome=$layout" --demo
  [ -f "$work/first/block.mitcad" ] || ui_fail "$layout: the file the design came from is gone"
  if grep -qF "$work/first" "$work/copies/block.mitcad"; then
    ui_fail "$layout: the copy names the folder of this computer"
  fi
  steps initial-folder-reopened "$layout: and after a restart" "--chrome=$layout" --open "$work/copies/block.mitcad"
done

ui_finish "UI initial folder test"
