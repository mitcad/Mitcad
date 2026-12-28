#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/print app/icons app/framework/Icons.cpp app/framework/TestDriver.cpp core/print-keys/src/table.rs
# check-all sources: tools/ui-scripts/print-pattern-icons.mitcad-ui tools/ui-scripts/print-pattern-icons.json
# The print patterns' icons in the settings form (mitcad#7112), on a private
# Xvfb display: the test driver's script
# tools/ui-scripts/print-pattern-icons.mitcad-ui (shared with the Windows
# test; it says what it does) on a design mitcad-cli makes from
# tools/ui-scripts/print-pattern-icons.json. That every pattern of the key
# table has an icon is the unit test app/tests/print_pattern_icons.cpp's.
# Usage: tools/ui-print-pattern-icons-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
ROOT=$(cd "$here/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-print-pattern-icons.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
"$CLI" run "$here/ui-scripts/print-pattern-icons.json" --save "$WORK/patterns.mitcad" > "$WORK/setup.log" 2>&1 || {
  cat "$WORK/setup.log" >&2
  exit 1
}
# The user's library in the test's own folder: empty.
export MITCAD_PRINT_LIBRARY_DIR=$WORK/print-library
export MITCAD_TEST_WORK=$WORK
ui_start_display
MITCAD_TEST_INPUT=$here/ui-scripts/print-pattern-icons.mitcad-ui MITCAD_TEST_STEP_MS=70 \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$WORK/patterns.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail 'print pattern icons driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'a pattern chosen with its icon, Auto without one, passed'
echo 'PASS: print pattern icons'
