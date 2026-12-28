#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp app/framework/CommandPanel.cpp
# check-all sources: app/commands/FontInput.cpp app/sketch/FontFiles.cpp core/model/data/fonts
# check-all sources: tools/ui-scripts/cam-v-carve-small-screen.mitcad-ui
# check-all sources: tools/ui-scripts/cam-v-carve-small-screen.json tools/ui-scripts/cam-v-carve.json tools/cli
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverViewCamera.cpp app/browser/BrowserPanel.cpp
# V-Carve's panel and the Browser's rows on the Windows build VM's screen,
# 1024 x 768 (mitcad#6351), in the Docked and the Floating layout
# (tools/ui-scripts/cam-v-carve-small-screen.mitcad-ui). The Browser shows
# few rows there: a row the steps click is scrolled into sight first, never
# clicked where it was before; the block is framed beside the panel, and
# the panel's lower rows are reached. What the V-Carves carve, saving and
# Edit as Sketch do not depend on the screen: tools/ui-cam-v-carve-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-v-carve-small-screen-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
export UI_SCREEN_WIDTH=1024 UI_SCREEN_HEIGHT=768
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-cam-v-carve-small-screen.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_WORK=$WORK
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-v-carve-small-screen.mitcad-ui
export MITCAD_CAM_LIBRARY_DIR=$WORK/cam-library
mkdir -p "$WORK/fonts"
cp "$ROOT/core/model/data/fonts/LiberationSans-Regular.ttf" "$WORK/fonts/"
"$CLI" run "$here/ui-scripts/cam-v-carve.json" --save "$WORK/block.mitcad" > "$WORK/cli.log" 2>&1 &&
  "$CLI" run "$here/ui-scripts/cam-v-carve-small-screen.json" --open "$WORK/block.mitcad" \
    --save "$WORK/docked.mitcad" >> "$WORK/cli.log" 2>&1 &&
  cp "$WORK/docked.mitcad" "$WORK/floating.mitcad" ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli"; exit 1; }
ui_start_display

# run_layout <name> [option…]: the script in one layout.
run_layout() {
  local name=$1
  shift
  echo "--- The $name layout on a screen of 1024 x 768"
  ui_start_app --ui=qt --no-mcp "$@" --open "$WORK/$name.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "CAM V-Carve small screen driver timed out ($name)"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the Browser's rows, the view and the panel's rows reached ($name)"
}
# Floating first, with its toolbar's labels: a Docked start turns them off in
# the settings both share.
run_layout floating --chrome=floating
UI_LAYOUT_PASS=docked run_layout docked
ui_finish "UI CAM V-Carve on a small screen: Browser rows, the block beside the panel, the panel's lower rows"
