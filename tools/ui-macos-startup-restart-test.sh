#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/StartupPreferences.cpp app/framework/StartupPreferences.hpp
# check-all sources: app/view/ViewController.cpp app/framework/SettingsWindow.cpp app/MainWindow.cpp
# check-all sources: tools/ui-scripts/macos-startup-restart.mitcad-ui
# Restart for the preferences read only at a start (mitcad#3008) in macOS's
# shared Qt Settings window: the steps tools/ui-scripts/macos-startup-restart.mitcad-ui
# on a saved design that mitcad-cli makes. Restart Now shows while a
# change waits (twice: Text size moved step by step, then Interface size),
# hides when the change is put back, never for the Theme alone, and no
# question is asked; clicked, MitCad quits to start again with the design.
# The Linux counterpart, with the Preferences dialog's question, is
# tools/ui-startup-restart-test.sh.
# Usage: bash tools/ui-macos-startup-restart-test.sh <app> <mitcad-cli> [out directory]
set -u
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ $# -lt 2 ] || [ $# -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [out directory]" >&2
  exit 2
fi
cli=$2
ui_init "$1" "${3:-ui-macos-startup-restart}"
export MITCAD_TEST_WORK=$UI_OUT/files
export MITCAD_TEST_STEP_MS=100
# The restart is logged, not started.
export MITCAD_TEST_NO_RESTART=1
mkdir -p "$MITCAD_TEST_WORK"
cat > "$MITCAD_TEST_WORK/plate.json" << 'JSON'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [-20, -20], "width": 40, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}
]
JSON
"$cli" run "$MITCAD_TEST_WORK/plate.json" --save "$MITCAD_TEST_WORK/plate.mitcad" \
  > "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; exit 1; }
UI_TIMEOUT=180
MITCAD_TEST_INPUT=$here/ui-scripts/macos-startup-restart.mitcad-ui \
  ui_run_app startup-restart --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/plate.mitcad"
# Anchored: the driver's trace of each step quotes the step's own pattern.
ui_expect_log '^Settings: Restart Now hidden$' 'Restart Now hidden when the Text size is back at this run'"'"'s'
ui_expect_log '^Startup restart: now, from the Settings window' 'Restart Now clicked'
ui_expect_log '^Restart [(]test, not started[)]: .*--open .*plate[.]mitcad' 'MitCad would start again with the design'
ui_expect_no_log 'TestDriver: FAIL' 'all assertions passed'
asked=$(grep -c '^Startup restart: asked' "$UI_LOG_FILE" || true)
if [ "$asked" = 0 ]; then
  ui_pass "no question in the Settings window"
else
  ui_fail "the Settings window asked $asked times"
fi
shown=$(grep -c '^Settings: Restart Now shown' "$UI_LOG_FILE" || true)
if [ "$shown" = 2 ]; then
  ui_pass "Restart Now shown twice, once per waiting change, not per step"
else
  ui_fail "Restart Now shown $shown times, not twice"
fi
if [ "$UI_FAILURES" -gt 0 ]; then
  echo "FAIL: startup restart in the Settings window; evidence in $UI_OUT"
  exit 1
fi
echo "PASS: startup restart in the Settings window; evidence in $UI_OUT"
