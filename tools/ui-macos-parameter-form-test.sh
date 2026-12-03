#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/forms/ParameterForm.cpp app/forms/FormPropertiesDialog.cpp app/browser/ParametersDialog.cpp tools/cli
# check-all sources: tools/ui-scripts/parameter-form.mitcad-ui tools/ui-scripts/parameter-form.json
# The design's form in Edit Parameters (mitcad#2691): the shared input
# script tools/ui-scripts/parameter-form.mitcad-ui of
# tools/ui-parameter-form-test.sh in the Qt frontend, on the design that
# mitcad-cli makes (tools/ui-scripts/parameter-form.json): the Form tab's
# sections and fields, Width typed, Holes hiding and showing Hole_D, Hole_D's
# reset button, Finish chosen, and Form Properties… giving Hole_D a label.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-parameter-form-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/parameter-form.json" --save "$MITCAD_TEST_WORK/parameter-form.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/parameter-form.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app parameter-form --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/parameter-form.mitcad"
ui_expect_log '^Parameter form: \[Size\] Width = 2 \(spin\), Finish = Matte finish \(dropdown\); \[Holes\] Holes = on \(checkbox\), Hole_D = 5 mm \(field, overridden\)$' 'the Form tab shows the sections and their fields'
ui_expect_log '^Parameter form sent: [{]"cmd":"configure","values":[{]"Width":3[}][}]$' 'Width typed sends one configure'
ui_expect_log 'Holes = off \(checkbox\), Hole_D = 5 mm \(field, overridden, hidden\)$' 'Holes off hides Hole_D'
ui_expect_log '^Parameter form sent: [{]"cmd":"configure","values":[{]"Hole_D":null[}][}]$' 'the reset button puts the formula back'
ui_expect_log '^Parameter form sent: [{]"cmd":"configure","values":[{]"Finish":"Gloss"[}][}]$' 'Finish is chosen from its drop-down'
ui_expect_log '^Form properties of Hole_D set$' 'Form Properties gives Hole_D a label'
ui_expect_log '^TestDriver: done' 'the form is shown, edited and its properties set'
ui_expect_no_log 'TestDriver: FAIL' 'no failed assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt parameter form'
