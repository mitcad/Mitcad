#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/BodyStencil.cpp app/view/BodyStencil.hpp app/view/ViewportDepth.hpp
# check-all sources: app/framework/TestDriverViewPixels.cpp app/framework/TestDriverViewCamera.cpp
# check-all sources: tools/ui-scripts/view-depth-put-back.mitcad-ui tools/ui-scripts/view-depth-put-back.json
# The 3D view's depth put back by drawing it, as with NVIDIA's driver 470
# (mitcad#8086, GitHub mitcad/Mitcad#2133, app/view/ViewportDepth.hpp), gives the
# picture that copying it back gives: a shaded, unselected filleted body with
# another behind it, high in the view and low in it, with Anti-aliasing Auto and
# Off, its front face without a hole after an orbit and a pan. Two starts with
# tools/ui-scripts/view-depth-put-back.mitcad-ui: MITCAD_VIEWPORT_DEPTH=copied,
# which saves the pictures, and =drawn, which is compared with them. What a
# Quadro K4100M with that driver draws, no renderer here can show.
#
# Runs headless on Xvfb (see ui-test-lib.sh), in the Floating layout (the
# layouts draw the view alike).
# Usage: tools/ui-view-depth-put-back-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-view-depth-put-back.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
script=$here/ui-scripts/view-depth-put-back.mitcad-ui
design=$work/view-depth-put-back.mitcad
"$cli" run "$here/ui-scripts/view-depth-put-back.json" --save "$design" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
# The first run's script: the same steps, its pictures saved.
sed -E "s/^expect-view-image ('[^']*') same [0-9]+\$/capture-view-image \1/" "$script" > "$work/save-pictures.mitcad-ui"

ui_start_display
export MITCAD_TEST_CHROME=floating
# No grid: its lines are made anew from where the camera was on its way, so
# that two starts draw a few of their pixels apart. No glides either.
mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[view]\ngrid=false\nanimate=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"

# run_way way script told: a start with the depth put back this way.
run_way() {
  export MITCAD_VIEWPORT_DEPTH=$1
  export MITCAD_TEST_INPUT=$2
  ui_start_app --ui=qt --no-mcp --chrome=floating --open "$design"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$1: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || {
    grep -n "TestDriver\|View body\|Viewport \|Visual style" "$UI_LOG" | tail -40 >&2
    ui_fail "$1: the driver failed"
    exit 1
  }
  UI_RUNNER=""
  ui_expect_log "Viewport depth put back by $3 (MITCAD_VIEWPORT_DEPTH=$1)" "$1: the depth is put back by $3"
  ui_expect_log 'TestDriver: done' "$1: the body is whole high and low in the view"
}

run_way copied "$work/save-pictures.mitcad-ui" 'copying it'
run_way drawn "$script" 'drawing it'
ui_finish "UI 3D view's depth put back by drawing it"
