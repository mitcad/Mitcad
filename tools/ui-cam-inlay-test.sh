#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamToolFit.cpp app/cam/CamToolFit.hpp app/cam/MainWindowCam.cpp
# check-all sources: app/cam/CamOperationSections.cpp core/cam/src/ops/inlay.rs core/cam/src/ops/vcarve.rs
# check-all sources: core/model-cam/src/document/cam/v_carve.rs
# check-all sources: tools/ui-scripts/cam-inlay.mitcad-ui tools/ui-scripts/cam-inlay.json
# Inlay's panel (mitcad#8015; docs/cam.md "Inlay"), the input script
# tools/ui-scripts/cam-inlay.mitcad-ui on the design of
# tools/ui-scripts/cam-inlay.json, in the Floating and the Docked layout: the
# pocket and the piece of one area, each in its own setup, the piece with a
# clearance tool and refused without a Maximum Stepdown; its values kept when
# it is opened again; both generate, simulate without a problem and post to
# their own depth.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-inlay-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-cam-inlay.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-inlay.mitcad-ui
# A window high enough for the panel's rows.
UI_SCREEN_HEIGHT=1100
ui_start_display

# inlay NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own.
inlay() {
  local name=$1
  shift
  echo "=== Inlay, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  export MITCAD_CAM_LIBRARY_DIR=$files/cam-library
  "$cli" run "$here/ui-scripts/cam-inlay.json" --save "$files/inlay.mitcad" > "$files/cli.log" 2>&1 ||
    { cat "$files/cli.log"; ui_fail "$name: mitcad-cli"; exit 1; }
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/inlay.mitcad"
  for _ in $(seq 1 1000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Inlay driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: the pocket and the piece added, kept, simulated and posted"
}

if ui_layout_pass floating; then
  inlay "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  inlay "Docked" --chrome=docked
fi
ui_finish 'UI Inlay: the pocket and the piece of one area, each in its own setup'
