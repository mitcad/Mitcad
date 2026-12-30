#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartAction.cpp app/MainWindowStart.cpp app/main.cpp app/files/FileOpenFilter.cpp
# check-all sources: app/files/MainWindowAutosave.cpp app/view/ViewController.cpp app/framework/AppSettings.cpp
# check-all sources: tools/ui-scripts/start-action-fixture.mitcad-ui tools/ui-scripts/start-action-open-last.mitcad-ui
# check-all sources: tools/ui-scripts/start-action-missing.mitcad-ui tools/ui-scripts/start-action-no-history.mitcad-ui
# check-all sources: tools/ui-scripts/start-action-browse.mitcad-ui tools/ui-scripts/start-action-new-design.mitcad-ui
# check-all sources: tools/ui-scripts/start-action-explicit.mitcad-ui tools/ui-scripts/start-action-show-page.mitcad-ui
# check-all sources: app/framework/TestDriverDocuments.cpp tools/cli
# Preferences › General › Start action (mitcad#3546, GitHub
# mitcad/Mitcad#1198): what an ordinary launch does after the Start page
# shows, one launch per step with the same user's settings:
#   fixture     a launch that opens last.mitcad (no Start page, no action);
#               Start action set to Open last design in Preferences
#   open-last   the next launch opens last.mitcad by itself, once
#   missing     last.mitcad moved away: the Start page stays, usable (its
#               New Design makes a design)
#   no-history  only an imported file on the recent list: the Start page
#   browse      Browse for a file: Open's file dialog, canceled: the page
#   new-design  New design, in the Docked layout: a new design, the page left
#   explicit    a launch that opens a file: the action does not run
#   show-page   Show Start page: no design tab, a Start title, both layouts
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-action-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-start-action.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/start-page.json" --save "$work/last.mitcad" || exit 1
export MITCAD_PROJECTS_DIR=$work/projects
mkdir -p "$MITCAD_PROJECTS_DIR"
ui_start_display

run_script() {
  local name=$1 script=$2
  shift 2
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script
  ui_start_app --ui=qt --no-mcp "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$name: the driver failed"; }
  UI_RUNNER=""
  grep -q '^TestDriver: FAIL' "$UI_LOG" && { cat "$UI_LOG" >&2; ui_fail "$name: a failed driver step"; exit 1; }
  ui_expect_log 'TestDriver: done' "$name: the steps"
}

# In the Docked twin too, up to show-page-floating: each launch saves the Start
# action that the next one checks, the Docked new-design browse's and the Docked
# show-page explicit's (mitcad#7779).
export MITCAD_START_PAGE=0
run_script fixture start-action-fixture.mitcad-ui --chrome=floating --open "$work/last.mitcad"
export MITCAD_START_PAGE=1
run_script open-last start-action-open-last.mitcad-ui --chrome=floating
ui_expect_log 'Start action: open_last_design' 'Open last design: the last design opened at launch'
mv -- "$work/last.mitcad" "$work/moved.mitcad" || exit 1
run_script missing start-action-missing.mitcad-ui --chrome=floating
ui_expect_log 'Start action: open_last_design not run (the last design is missing)' \
  'Open last design: a missing design leaves the Start page'
run_script no-history start-action-no-history.mitcad-ui --chrome=floating
ui_expect_log 'Start action: open_last_design not run (no recent design)' \
  'Open last design: no recent design leaves the Start page'
run_script browse start-action-browse.mitcad-ui --chrome=floating
ui_expect_log 'Start action: browse' 'Browse for a file: the file dialog at launch'
if ui_layout_part docked; then
  run_script new-design start-action-new-design.mitcad-ui --chrome=docked
  ui_expect_log 'Start action: new_design' 'New design: a new design at launch (Docked)'
fi
run_script explicit start-action-explicit.mitcad-ui --chrome=floating --open "$work/moved.mitcad"
ui_expect_log 'Start page at launch: off (a file opens)' 'A file given at launch: no Start page, no action'
# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7779).
if ui_layout_pass floating; then
  run_script show-page-floating start-action-show-page.mitcad-ui --chrome=floating
fi
if ui_layout_part docked; then
  run_script show-page-docked start-action-show-page.mitcad-ui --chrome=docked
fi
ui_finish 'UI Start action at launch'
