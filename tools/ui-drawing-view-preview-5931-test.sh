#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/view/ViewController.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: app/framework/TestDriverSketch.cpp core/model-api/src/drawings.rs
# check-all sources: core/model-api/src/drawing_view_preview.rs
# check-all sources: tools/ui-scripts/drawing-view-preview-5931.mitcad-ui
# check-all sources: tools/ui-scripts/drawing-view-preview-5931-off.mitcad-ui
# check-all sources: tools/ui-scripts/drawing-view-preview-5931.json
# Previews of views being placed (mitcad#5931) through the real UI, the
# input script tools/ui-scripts/drawing-view-preview-5931.mitcad-ui on a
# design that mitcad-cli makes (tools/ui-scripts/drawing-view-preview-5931.json:
# a block and its front view at 1:1), in the Docked layout and again in the
# Floating one: Base View at 1:2 shows the view's outline at its scale where
# the click puts it, moved without asking the model again, and the click
# places it there from the projection cache in one undo step; Projected
# View shows the right view kept in line with its parent, worked out in a
# job once the pointer rests; Detail View at 5:1 shows the detail where it
# goes and Esc places nothing; Esc stops Projected View's job. Then, started with Preview drawing views
# while placing off in the settings (as saved before a restart),
# tools/ui-scripts/drawing-view-preview-5931-off.mitcad-ui: nothing is
# asked for a preview, the detail shows its quick box, the views are placed
# as before.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-view-preview-5931-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-drawing-view-preview-5931.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/drawing-view-preview-5931.json" --save "$work/block.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; ui_fail 'mitcad-cli: the design'; }
echo "ok   a block and its front view at 1:1"
ui_start_display

# run <script> <what> [app arguments...]: the input script once.
run() {
  local script=$1 what=$2
  shift 2
  export MITCAD_TEST_INPUT=$here/ui-scripts/$script
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "$@" --open "$work/block.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "view preview driver timed out ($what)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'TestDriver: done' "$what"
  UI_RUNNER=""
}

run drawing-view-preview-5931.mitcad-ui \
  'the views shown where they go at their scale, placed from the cache, Esc places nothing (Docked)'
# Its place follows the pointer, which lands on a pixel: the input script
# checks it to the millimetre; here its size and scale.
ui_expect_log ', 20.0 x 10.0 mm, scale 0.5, ' 'Base View at 1:2 shown at the pointer at its size (Docked)'
ui_expect_log 'in a job, 1 projected' 'the projected view worked out in a job (Docked)'
run drawing-view-preview-5931.mitcad-ui \
  'the views shown where they go at their scale, placed from the cache, Esc places nothing (Floating)' \
  --chrome=floating
ui_expect_log ' mm, scale 5, ' 'the detail at 5:1 shown where it goes (Floating)'

# Preview drawing views while placing off, as saved before a restart.
conf=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
mkdir -p "$(dirname "$conf")"
printf '\n[drawing]\npreviewViewsWhilePlacing=false\n' >> "$conf"
run drawing-view-preview-5931-off.mitcad-ui 'no preview asked with the setting off, the quick box only'
ui_finish 'UI drawing: previews of views being placed'
