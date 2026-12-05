#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/sketch/Sketch3dSnaps.cpp app/sketch/Sketch3dTools.cpp
# check-all sources: app/MainWindow.cpp app/browser/BrowserController.cpp core/model/src/document/selectable.rs
# check-all sources: tools/ui-scripts/selectable-snaps.mitcad-ui tools/ui-scripts/selectable-snaps.json
# The drawing tools' snaps leave out a sketch whose Selectable is off
# (mitcad#3431, follow-up of mitcad#3244) through the real UI, the input
# script tools/ui-scripts/selectable-snaps.mitcad-ui on a design that
# mitcad-cli makes (tools/ui-scripts/selectable-snaps.json): with two
# visible reference sketches, a 3D sketch's Line snaps onto both lines;
# with one of them not selectable, a click on its line or at its end snaps
# to nothing of it, while the other sketch's line still snaps; selectable
# again, it snaps again.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-selectable-snaps-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-selectable-snaps.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/selectable-snaps.json" --save "$work/selectable-snaps.mitcad" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
}
ui_start_display
export MITCAD_TEST_INPUT=$here/ui-scripts/selectable-snaps.mitcad-ui
ui_start_app --ui=qt --no-mcp --open "$work/selectable-snaps.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'selectable snaps driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log ' of Far (F2))' 'the other sketch'"'"'s line snapped onto'
ui_expect_log 'Unselectable in the view: F1' 'Near left out of the view'"'"'s picks'
ui_expect_log 'TestDriver: done' 'a click on Near'"'"'s line snaps to nothing of it while it is not selectable'
ui_finish 'UI selectable snaps'
