#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp app/view/ViewController.cpp
# check-all sources: app/view/PreferencesRestore.cpp app/framework/SettingsTransfer.cpp app/MainWindow.cpp
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp tools/cli
# check-all sources: tools/ui-scripts/sketch-fit-on-edit.mitcad-ui tools/ui-scripts/sketch-fit-on-edit-restart.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-fit-on-edit.json
# Preferences › Sketch › Apply Fit on sketch edit and Fit zoom (mitcad#3214,
# GitHub mitcad/Mitcad#793) through the real UI, on a design that
# mitcad-cli makes (tools/ui-scripts/sketch-fit-on-edit.json: a hidden
# sketch far off two boxes). First start, Floating, a fresh profile
# (tools/ui-scripts/sketch-fit-on-edit.mitcad-ui): off, Edit Sketch does not
# fit; on, it frames the sketch as Fit does (also an isolated body), Fit
# zoom 200 % zooms that view in about its centre, Fit zoom follows the check
# box, and Finish Sketch puts back the view before the edit. Second start,
# Docked, the same settings (sketch-fit-on-edit-restart.mitcad-ui): the
# preferences kept, the framing as Fit's, Restore Defaults back to off and
# 100 %, then no fit again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-fit-on-edit-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-fit-on-edit.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
"$cli" run "$here/ui-scripts/sketch-fit-on-edit.json" --save "$work/fit.mitcad" || exit 1
ui_start_display

# run <script> <layout>: the script's start, to its end.
run() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --chrome="$2" --open "$work/fit.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "sketch fit on edit driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}

echo "=== First start, Floating"
run sketch-fit-on-edit floating
ui_expect_log 'Preferences: apply Fit on sketch edit on' 'the preference turned on in Preferences › Sketch'
ui_expect_log 'Sketch edit: view fitted (zoom 100%)' 'Edit Sketch framed the sketch as Fit does'
ui_expect_log 'Fit: the isolated bodies' 'an isolated body framed'
ui_expect_log 'Preferences: fit zoom 200%' 'Fit zoom set to 200 %'
ui_expect_log 'Sketch edit: view fitted (zoom 200%)' 'the fitted view zoomed in'
ui_expect_log 'TestDriver: done' 'off: no fit; on: the framing of Fit, zoomed by Fit zoom; the view restored'

echo "=== Second start, Docked"
run sketch-fit-on-edit-restart docked
ui_expect_log 'Preferences: fit zoom 100%' 'the kept 200 % set back to 100 %'
ui_expect_log 'Preferences: restore defaults, current group: sketch' 'Restore Defaults of the Sketch page'
ui_expect_log 'TestDriver: done' 'kept across the restart, the framing of Fit Docked, the defaults restored'
ui_finish 'UI sketch fit on edit'
