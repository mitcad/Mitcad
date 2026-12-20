#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/forms/FormData.cpp app/forms/FormData.hpp app/forms/ParameterForm.cpp
# check-all sources: app/forms/ParameterForm.hpp app/forms/FormPropertiesDialog.cpp app/forms/FormPropertiesDialog.hpp
# check-all sources: app/browser/ParametersDialog.cpp app/browser/ParametersDialog.hpp app/framework/TestDriver.cpp tools/cli
# check-all sources: app/framework/IconSizeStyle.cpp app/framework/TestDriverWidgets.cpp
# check-all sources: tools/ui-scripts/parameter-form.mitcad-ui tools/ui-scripts/parameter-form.json
# The design's form in Edit Parameters (mitcad#2691, docs/parameter-forms.md)
# through the real UI, the shared input script
# tools/ui-scripts/parameter-form.mitcad-ui (also run by the Windows and
# macOS wrappers) on a design that mitcad-cli makes
# (tools/ui-scripts/parameter-form.json): a shelf bracket's published
# parameters in two groups.
#   - The Form tab shows a section per group and a control per field.
#   - Width typed sends one configure.
#   - Holes off hides Hole_D, on shows it again.
#   - Hole_D's reset button puts its formula back.
#   - Finish is chosen from its drop-down's labels.
#   - Form Properties… gives Hole_D a label; its OK and Cancel have no
#     icon (mitcad#5569; the script's expect-widget-property steps, a
#     failed one stops the driver).
# On Qt's GTK platform theme (QT_QPA_PLATFORMTHEME=gtk3), which gave a
# dialog's standard buttons its red cross and green check icons.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-parameter-form-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-parameter-form.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/parameter-form.mitcad-ui
"$cli" run "$here/ui-scripts/parameter-form.json" --save "$work/parameter-form.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/parameter-form.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the parameter form driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail 'the parameter form driver failed'; exit 1; }
ui_expect_log 'Parameter form: [Size] Width = 2 (spin), Finish = Matte finish (dropdown); [Holes] Holes = on (checkbox), Hole_D = 5 mm (field, overridden)' 'the Form tab shows the sections and their fields'
ui_expect_log 'Parameter form sent: {"cmd":"configure","values":{"Width":3}}' 'Width typed sends one configure'
ui_expect_log 'Holes = off (checkbox), Hole_D = 5 mm (field, overridden, hidden)' 'Holes off hides Hole_D'
ui_expect_log 'Parameter form sent: {"cmd":"configure","values":{"Hole_D":null}}' 'the reset button puts the formula back'
ui_expect_log 'Parameter form sent: {"cmd":"configure","values":{"Finish":"Gloss"}}' 'Finish is chosen from its drop-down'
ui_expect_log 'Form properties of Hole_D set' 'Form Properties gives Hole_D a label'ui_expect_log 'TestDriver: done' 'the form is shown, edited and its properties set'
ui_finish 'UI Edit Parameters form'
