#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/forms/HeldEdits.cpp app/forms/HeldEdits.hpp app/forms/FormData.cpp app/forms/FormData.hpp
# check-all sources: app/forms/ParameterForm.cpp app/forms/ParameterForm.hpp
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp app/MainWindowParameterEdits.cpp
# check-all sources: core/model-api/src/parameter_forms.rs core/model/src/document/configurations.rs
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverWidgets.cpp tools/cli
# check-all sources: app/framework/TestDriverWindowFit.cpp
# check-all sources: tools/ui-scripts/parameter-form-apply.json tools/ui-scripts/parameter-form-apply.mitcad-ui
# Several parameters applied together on Edit Parameters' Form tab
# (mitcad#6708, GitHub mitcad/Mitcad#1934) through the real UI, on the design
# mitcad-cli makes of tools/ui-scripts/parameter-form-apply.json, in the
# Floating layout and then in the Docked one:
# tools/ui-scripts/parameter-form-apply.mitcad-ui. Update on each change
# (mitcad#7396) is whole beside the buttons in a narrow and in a wide window
# and stays off when the window is opened again; with it off, ten fields
# changed compute the design once, on Apply Changes, as one undo step; the form's conditions, warnings and refusals follow the edits
# held; Revert Changes, and the question on leaving the tab, closing the
# window and starting a command. A picture of the tab with the ten edits
# held in each layout stays in the work folder
# (build/ui-parameter-form-apply${UI_PASS_SUFFIX-}, overwritten by the next run).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-parameter-form-apply-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-parameter-form-apply${UI_PASS_SUFFIX-}
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/parameter-form-apply.mitcad
"$cli" run "$here/ui-scripts/parameter-form-apply.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design"; exit 1; }
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/parameter-form-apply.mitcad-ui
ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "--- $layout: ten parameters held and applied together"
  export PARAMETER_FORM_LAYOUT=$layout
  ui_start_app --ui=qt --no-mcp --chrome="$layout" --open "$file"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$layout: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$layout: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: held, refused, reverted, asked about and applied"
  [ -s "$work/parameter-form-apply-$layout.png" ] || ui_fail "no picture of the Form tab ($layout)"
  echo "ok   picture: $work/parameter-form-apply-$layout.png"
done
ui_finish 'UI parameter form: several changes applied together'
