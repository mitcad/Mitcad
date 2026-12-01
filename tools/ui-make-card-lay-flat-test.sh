#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/print/MakeBodyCard.cpp app/MainWindowMake.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/document/print_bed.rs tools/cli
# The Make card's Lay Flat (mitcad#2910), the shared input script
# tools/ui-scripts/make-card-lay-flat.mitcad-ui (also run by
# tools/ui-windows-make-card-lay-flat-test.ps1 and
# tools/ui-macos-make-card-lay-flat-test.sh) on a box: the body selected on
# the Make tab shows its card with On the bed Automatic and Lay Flat
# greyed; its top selected, Lay Flat sets the top as the body's print
# orientation; the design saved keeps it with the body (print_bed_face
# F1:top), and undo takes it away.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-make-card-lay-flat-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-make-card-lay-flat.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/make-card-lay-flat.mitcad-ui
FILE=$WORK/make-card-lay-flat.mitcad
"$CLI" run "$here/ui-scripts/make-card-lay-flat.json" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$FILE"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "Make card Lay Flat driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' "the Make card's Lay Flat lays the body on the selected face"
# The design saved keeps the top as the body's print bed face.
[ "$(jq -c '.bodies[0].print_bed_face' "$FILE")" = '"F1:top"' ] ||
  ui_fail "the file keeps $(jq -c '.bodies[0].print_bed_face' "$FILE"), not F1:top"
echo "ok   the file keeps F1:top as the body's print bed face"
ui_finish "UI the Make card's Lay Flat"
