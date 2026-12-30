#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineHistoryList.cpp app/browser/BrowserController.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp core/model/src/document/timeline_entries.rs core/model/src/document/components.rs
# check-all sources: app/framework/TestDriver.cpp core/model-api/src/placement_features.rs tools/cli
# check-all sources: tools/ui-scripts/timeline-entries.mitcad-ui tools/ui-scripts/timeline-entries-reopen.mitcad-ui
# check-all sources: tools/ui-scripts/timeline-entries.json
# When components were made and copied, in the Timeline (mitcad#6671,
# GitHub mitcad/Mitcad#1791), through the real UI: the shared scripts
# tools/ui-scripts/timeline-entries.mitcad-ui (the Floating layout: New
# Component, two Pastes and Paste New by the Browser's menus, a feature made
# between the two pastes, the strip, the History list and the filter) and
# timeline-entries-reopen.mitcad-ui (the saved design in the Docked layout:
# the same order, a copy's own mark, the playback buttons beside entries).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timeline-entries-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-timeline-entries.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/timeline-entries.json" --save "$work/timeline-entries.mitcad" || exit 1
ui_start_display

# run_script <name> <layout>: one of the shared scripts on the design, in
# that layout, until the script ends the app.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-recovery "--chrome=$2" --open "$work/timeline-entries.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

run_script timeline-entries floating
ui_expect_log 'TestDriver: done' 'a feature made between two pastes, in the strip and the History list'
run_script timeline-entries-reopen docked
ui_expect_log 'TestDriver: done' 'the saved design has it there, a picked copy marks its own Paste'
ui_finish 'UI timeline entries of made and copied components'
