#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartAction.cpp app/MainWindowStart.cpp app/main.cpp app/files/FileOpenFilter.cpp
# check-all sources: app/files/MainWindowAutosave.cpp app/view/ViewController.cpp app/framework/AppSettings.cpp
# check-all sources: tools/ui-scripts/start-action-fixture.mitcad-ui tools/ui-scripts/start-action-open-last.mitcad-ui
# check-all sources: tools/ui-scripts/start-action-missing.mitcad-ui tools/ui-scripts/start-action-no-history.mitcad-ui
# check-all sources: tools/ui-scripts/start-action-browse.mitcad-ui tools/ui-scripts/start-action-new-design.mitcad-ui
# check-all sources: tools/ui-scripts/start-action-explicit.mitcad-ui tools/ui-scripts/start-action-show-page.mitcad-ui
# check-all sources: app/framework/TestDriverDocuments.cpp tools/cli
# Preferences › General › Start action (mitcad#3546, mitcad#3738) on macOS,
# the shared scripts of tools/ui-start-action-test.sh in the Qt frontend,
# one launch per script with the same user's settings (Preferences is the
# Settings window here, which applies a choice as it is made): a launch
# that opens last.mitcad sets Open last design; the next opens it by
# itself; moved away, the Start page stays and its New Design works; only
# an imported file on the recent list, the page; Browse for a file, Open's
# file dialog (MitCad's own, --no-native-dialogs, as the script finds it
# by its title), canceled: the page; New design in the Docked layout; a
# launch that opens a file: no action. Show Start page gives the Start
# title and leaves no design tab in either layout.
# Usage: tools/ui-macos-start-action-test.sh <app> <mitcad-cli> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> <output directory>" >&2
  exit 2
fi
ui_init "$1" "$3"
ui_fixture_documents
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_ROOT/files MITCAD_TEST_STEP_MS=100
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/start-page.json" --save "$MITCAD_TEST_WORK/last.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; echo 'FAIL: last.mitcad'; exit 1; }
ui_pass 'the design is made'

# run name script arguments...: one launch with a shared script.
run() {
  local name=$1 script=$2
  shift 2
  MITCAD_TEST_INPUT=$here/ui-scripts/$script \
    ui_run_app "start-action-$name" --ui=qt --no-recovery --no-mcp --no-native-dialogs "$@"
  ui_expect_log '^TestDriver: done' "$name: the steps"
  ui_expect_no_log 'TestDriver: FAIL' "$name: no failed step"
}

export MITCAD_START_PAGE=0
run fixture start-action-fixture.mitcad-ui --chrome=floating --open "$MITCAD_TEST_WORK/last.mitcad"
export MITCAD_START_PAGE=1
run open-last start-action-open-last.mitcad-ui --chrome=floating
ui_expect_log '^Start action: open_last_design$' 'Open last design: the last design opened at launch'
mv -- "$MITCAD_TEST_WORK/last.mitcad" "$MITCAD_TEST_WORK/moved.mitcad" || exit 1
run missing start-action-missing.mitcad-ui --chrome=floating
ui_expect_log '^Start action: open_last_design not run \(the last design is missing\)$' \
  'Open last design: a missing design leaves the Start page'
run no-history start-action-no-history.mitcad-ui --chrome=floating
ui_expect_log '^Start action: open_last_design not run \(no recent design\)$' \
  'Open last design: no recent design leaves the Start page'
run browse start-action-browse.mitcad-ui --chrome=floating
ui_expect_log '^Start action: browse$' 'Browse for a file: the file dialog at launch'
run new-design start-action-new-design.mitcad-ui --chrome=docked
ui_expect_log '^Start action: new_design$' 'New design: a new design at launch (Docked)'
run explicit start-action-explicit.mitcad-ui --chrome=floating --open "$MITCAD_TEST_WORK/moved.mitcad"
ui_expect_log '^Start page at launch: off \(a file opens\)$' 'A file given at launch: no Start page, no action'
run show-page-floating start-action-show-page.mitcad-ui --chrome=floating
run show-page-docked start-action-show-page.mitcad-ui --chrome=docked
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Start action at launch (mitcad#3546)'
