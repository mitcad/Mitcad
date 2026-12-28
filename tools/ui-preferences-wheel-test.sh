#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Application.cpp app/view/ViewController.cpp
# check-all sources: tools/ui-scripts/preferences-wheel.mitcad-ui
# The shared Preferences wheel regression (mitcad#3679) in both layouts.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/preferences-wheel.mitcad-ui
export MITCAD_TEST_PREFERENCES_DONE=Escape
ui_start_display
for chrome in docked floating; do
  ui_layout_pass "$chrome" || continue
  ui_start_app --ui=qt --no-mcp "--chrome=$chrome"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2>/dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail "Preferences wheel driver timed out ($chrome)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'TestDriver: done' "Preferences wheel assertions passed ($chrome)"
  ui_stop_app
done
ui_finish 'UI Preferences wheel'
