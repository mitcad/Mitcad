#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/CamTexturePanel.cpp app/cam/CamTexturePanel.hpp app/cam/CamToolFit.cpp
# check-all sources: app/cam/MainWindowCam.cpp app/cam/CamOperationSections.cpp core/cam/src/ops/texture.rs
# check-all sources: core/model-cam/src/document/cam/texture.rs
# check-all sources: tools/ui-scripts/cam-texture.mitcad-ui tools/ui-scripts/cam-texture.json
# Texture's panel (GitHub #2036; docs/cam.md "Texture"), the input script
# tools/ui-scripts/cam-texture.mitcad-ui on the design of
# tools/ui-scripts/cam-texture.json, in the Floating and the Docked layout: a
# texture of the stock's outline, a second one that follows the block's
# surface in a narrow window, the first opened again, cancelled and edited;
# both generate, simulate without a problem and post.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-texture-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-cam-texture.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/cam-texture.mitcad-ui
# A window high enough for the panel's rows.
UI_SCREEN_HEIGHT=1100
ui_start_display

# texture NAME [app arguments]: the script's steps in one layout, on a new
# copy of the design in a folder of its own.
texture() {
  local name=$1
  shift
  echo "=== Texture, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  export MITCAD_CAM_LIBRARY_DIR=$files/cam-library
  "$cli" run "$here/ui-scripts/cam-texture.json" --save "$files/texture.mitcad" > "$files/cli.log" 2>&1 ||
    { cat "$files/cli.log"; ui_fail "$name: mitcad-cli"; exit 1; }
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/texture.mitcad"
  for _ in $(seq 1 1000); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Texture driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: the textures added, cancelled, edited, simulated and posted"
}

if ui_layout_pass floating; then
  texture "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  texture "Docked" --chrome=docked
fi
ui_finish 'UI Texture: the stock'"'"'s outline, a surface, an edit and the program'
