#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser app/framework/MoveToComponentDialog.cpp app/framework/TestDriver.cpp
# check-all sources: core/model-commands/src/document/move_destination.rs core/model/src/document/move_features.rs
# check-all sources: core/model/src/features/construction/plane.rs core/model-api/src/move_features.rs tools/cli
# check-all sources: tools/ui-scripts/browser-move-to-component.json
# check-all sources: tools/ui-scripts/browser-move-to-component.mitcad-ui
# Body, sketch and construction rows moved into another component from the
# Browser (mitcad#3413, GitHub mitcad/Mitcad#1141 and #1143) through the
# real UI (tools/ui-scripts/browser-move-to-component.mitcad-ui) on a design
# mitcad-cli makes (tools/ui-scripts/browser-move-to-component.json):
#   - Plane1's row menu offers Move to Component…, the dialog lists it.
#   - Plane1 dragged onto a component placed twice and onto its own
#     component: refused before the release, the model's reason in the
#     note, nothing changes.
#   - Plane1 dragged into Child:1 (turned and moved): one undo step.
#   - Sketch1 dragged into Child:1: its extrusion and body go with it, so
#     Move to Component asks on that destination; one undo step.
#   - The destination's colors in the light and the dark theme, in the
#     Docked and the Floating layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-browser-move-to-component-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-browser-move-to-component.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
design=$work/browser-move-to-component.mitcad
# Qt's GTK platform theme gives the palettes: the generic one has no dark
# scheme and ignores the script's color-scheme step.
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
export MITCAD_TEST_INPUT=$here/ui-scripts/browser-move-to-component.mitcad-ui
"$cli" run "$here/ui-scripts/browser-move-to-component.json" --save "$design" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail 'mitcad-cli'
}
ui_start_display

# run_layout <name> <chrome>: the script in one layout.
run_layout() {
  ui_start_app --ui=qt --no-mcp --no-recovery "--chrome=$2" --open "$design"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "browser move to component: driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Moved Plane1 to Root/Child:1' "Plane1 dragged into Child:1 ($1)"
  ui_expect_log 'Moved Sketch1 to Root/Child:1' "Sketch1 with its extrusion, asked first ($1)"
  ui_expect_log 'TestDriver: done' "the drags and the menu ($1)"
}

if ui_layout_part docked; then
  run_layout docked docked
fi
run_layout floating floating
ui_finish 'UI Browser Move to Component'
