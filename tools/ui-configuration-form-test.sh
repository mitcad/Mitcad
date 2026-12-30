#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/ConfigurationBar.cpp app/browser/ConfigurationBar.hpp
# check-all sources: app/browser/MainWindowConfigurationPanel.cpp app/browser/MainWindowFavoriteParameters.cpp
# check-all sources: app/browser/FavoriteParametersCard.cpp app/MainWindowDocks.cpp
# check-all sources: app/forms/ParameterForm.cpp app/forms/ParameterForm.hpp app/forms/FormData.cpp
# check-all sources: app/framework/FloatingLayout.cpp app/framework/GlassCard.cpp app/framework/TestDriver.cpp
# check-all sources: tools/cli tools/ui-scripts/configuration-form.json
# check-all sources: tools/ui-scripts/configuration-form.mitcad-ui
# check-all sources: tools/ui-scripts/configuration-form-restart.mitcad-ui
# One card, not two (mitcad#2691, the owner 29.11.2026) through the real UI,
# on the design mitcad-cli makes of tools/ui-scripts/configuration-form.json
# (the options Width, published, and Height, not published; the published
# parameter Depth; a preset), in the Floating layout and then in the Docked
# one. tools/ui-scripts/configuration-form.mitcad-ui: the Configuration
# panel shows the design's form (its fields and preset chooser in place of
# the bar's own choosers of those options) and the Published Parameters
# panel is hidden, also when MANAGE > Published is turned on (the message
# band says where the parameters are); the form's fields edit the design in
# one undo step each; with nothing published the form leaves the panel, the
# bar's choosers come back and the Published Parameters panel shows as
# chosen; published again, one card again.
# tools/ui-scripts/configuration-form-restart.mitcad-ui: a second start with
# the panel chosen shown finds the form in the Configuration panel and the
# Published Parameters panel hidden. A picture of the Configuration panel
# with the form in each layout stays in the work folder
# (build/ui-configuration-form${UI_PASS_SUFFIX-}, overwritten by the next run).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-configuration-form-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
# Work folder in the build tree, read after the run: its pictures are for a person
# to look at.
work=$root/build/ui-configuration-form${UI_PASS_SUFFIX-}
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/configuration-form.mitcad
"$cli" run "$here/ui-scripts/configuration-form.json" --save "$file" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design"; exit 1; }
export MITCAD_TEST_WORK=$work
ui_start_display

# run_script <script> <layout> <what>: the app on the design in that
# layout, driven by the script to its end.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1
  export CONFIGURATION_FORM_LAYOUT=$2
  ui_start_app --ui=qt --no-mcp --chrome="$2" --open "$file"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$3: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$3: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$3"
}

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "--- $layout: the form in the Configuration panel, the Published Parameters panel hidden"
  run_script configuration-form.mitcad-ui "$layout" "Configuration form ($layout)"
  ui_expect_log 'Favorite parameters panel: in the Configuration panel' "$layout: one card while the form is in the Configuration panel"
  ui_expect_log 'Message band: info The published parameters are in the Configuration panel' "$layout: the toggle says where they are"
  ui_expect_log 'Favorite parameters panel: on its own again' "$layout: the card again without the form"
  [ -s "$work/configuration-form-$layout.png" ] || ui_fail "no picture of the Configuration panel ($layout)"
  echo "ok   picture: $work/configuration-form-$layout.png"
  echo "--- $layout: the next start, the panel chosen shown"
  run_script configuration-form-restart.mitcad-ui "$layout" "Configuration form at the start ($layout)"
  ui_expect_log 'Favorite parameters panel at the start: shown (as chosen)' "$layout: the panel chosen shown"
  ui_expect_log 'Favorite parameters panel: hidden' "$layout: turned off again"
done
ui_finish 'UI configuration form test'
