#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/TexturedBody.hpp app/view/InstancedCopies.cpp
# check-all sources: app/framework/Appearances.cpp app/MainWindow.cpp tools/cli
# check-all sources: tools/ui-scripts/clear-appearances.mitcad-ui tools/ui-scripts/clear-appearances.json
# Clear appearances see-through in the shaded view (mitcad#8199), through the
# real UI: the input script tools/ui-scripts/clear-appearances.mitcad-ui on the
# design mitcad-cli makes from tools/ui-scripts/clear-appearances.json. A red
# slab shows through bodies of Glass and Polycarbonate, through clear faces and
# through placed copies, which clicks still take, also zoomed out over another
# body's edge close behind them, and after being hidden and shown; an
# appearance made opaque and clear again in the same color is drawn anew. The
# view draws the same in both layouts, so one pass.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-clear-appearances-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-clear-appearances.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/clear-appearances.mitcad-ui
# The look each body is drawn in, compared with its appearance.
export MITCAD_LOG_BODY_LOOKS=1
# A hidden body is set aside however quickly it was drawn.
export MITCAD_TEST_PARK_MIN_DRAW_MS=0
"$cli" run "$here/ui-scripts/clear-appearances.json" --save "$work/clear-appearances.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log" >&2; echo "FAIL: mitcad-cli: the design"; exit 1; }
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/clear-appearances.mitcad"
for _ in $(seq 1 300); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the clear appearances driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "the driver failed"; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "clear bodies, faces and copies show what is behind them and are still picked"
ui_finish "UI clear appearances"
