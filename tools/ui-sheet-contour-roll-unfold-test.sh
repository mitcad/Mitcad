#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/framework/CommandSession.cpp
# check-all sources: app/framework/TestDriver.cpp core/model/src/sheet core/model-leaves/src/sheet tools/cli
# check-all sources: tools/ui-scripts/sheet-contour-roll-unfold.mitcad-ui tools/ui-scripts/sheet-contour-roll-unfold.json
# Unfold and Refold of a contour roll (mitcad#5719, GitHub #1793) through
# the real UI, the input script
# tools/ui-scripts/sheet-contour-roll-unfold.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/sheet-contour-roll-unfold.json): a face
# of a U channel rolled along a path is taken as Unfold's Fixed Face with no
# Bends, the roll lies flat, and Refold rolls it again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-contour-roll-unfold-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sheet-contour-roll-unfold.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-contour-roll-unfold.mitcad-ui
design=$work/sheet-contour-roll-unfold.mitcad
"$cli" run "$here/ui-scripts/sheet-contour-roll-unfold.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet contour roll unfold driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Unfold Fixed Face: 1 face' 'a face of the roll was taken as the Fixed Face'
ui_expect_log 'Added Unfold as F5' 'the roll was laid flat'
ui_expect_log 'Added Refold as F6' 'the roll was rolled again'
ui_expect_log 'TestDriver: done' 'Unfold and Refold took the contour roll'
ui_finish 'UI sheet contour roll unfold'
