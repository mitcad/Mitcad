#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCamTurning.cpp core/model-cam/src/cam/threading.rs core/model/src/cam/mod.rs
# check-all sources: core/model-cam/src/document/cam/turning.rs core/model-cam/src/document/cam.rs
# check-all sources: core/model/src/document/threads.rs core/model-api/src/threads.rs core/model-api/src/cam.rs tools/cli
# check-all sources: tools/ui-scripts/cam-threading-3641.mitcad-ui tools/ui-scripts/cam-threading-3641.json
# Insert Tip Radius on Turn Threading (mitcad#3641, GitHub
# mitcad/Mitcad#1253, app/COMMANDS.md "Turn Threading from the thread table
# and the picked face"), the input script
# tools/ui-scripts/cam-threading-3641.mitcad-ui on a rod turned on a lathe
# (tools/ui-scripts/cam-threading-3641.json), in the Floating and the Docked
# layout: the field's placeholder names the chosen tool's tip and number
# (full-profile T4, partial-profile T5), a typed radius moves Thread Depth's
# placeholder at once, with the 1/2-13 UNC standard and without one; below
# zero refused; OK keeps it, Generate cuts as the placeholder said; reopened
# with it, cleared, OK and saved without it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-threading-3641-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
ROOT=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-cam-threading-3641.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-threading-3641.mitcad-ui
ui_start_display

# tip_radius NAME [app arguments]: the script's steps in one layout, on a
# new copy of the design in a folder of its own.
tip_radius() {
  local name=$1
  shift
  echo "=== Insert Tip Radius, $name"
  local files=$WORK/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  export MITCAD_CAM_LIBRARY_DIR=$files/cam-library
  "$CLI" run "$here/ui-scripts/cam-threading-3641.json" --save "$files/cam-threading.mitcad" > "$files/cli.log" 2>&1 ||
    { cat "$files/cli.log"; ui_fail "$name: mitcad-cli"; exit 1; }
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/cam-threading.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Insert Tip Radius driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$name: the placeholders, the typed radius, the refusal, Generate, reopened, cleared and saved"
  # Saved without the radius, the operation keeping the correction.
  grep -q '"tip_corrected": *true' "$files/cam-threading.mitcad" ||
    { ui_fail "$name: the saved operation does not keep tip_corrected"; exit 1; }
  if grep -q '"tip_radius": *"' "$files/cam-threading.mitcad"; then
    ui_fail "$name: a cleared Insert Tip Radius was saved"
    exit 1
  fi
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  tip_radius "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  tip_radius "Docked" --chrome=docked
fi
ui_finish "UI CAM threading: Insert Tip Radius in Threading's panel"
