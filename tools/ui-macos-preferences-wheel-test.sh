#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Application.cpp app/view/ViewController.cpp
# check-all sources: tools/ui-scripts/preferences-wheel.mitcad-ui
# The shared Preferences wheel regression (mitcad#3679) in Qt Settings.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 2 ]; then
  echo 'usage: ui-macos-preferences-wheel-test.sh <app> <output>' >&2
  exit 2
fi
ui_init "$1" "$2"
export MITCAD_TEST_PREFERENCES_DONE=ctrl+w
MITCAD_TEST_INPUT=$here/ui-scripts/preferences-wheel.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app preferences-wheel --ui=qt --no-native-dialogs --no-recovery --no-mcp
ui_expect_log '^TestDriver: done' 'Preferences wheel assertions passed'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Preferences wheel'
