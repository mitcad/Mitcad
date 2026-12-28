#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionHover.cpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/TestDriverOrbitCenter.cpp app/commands/SweepCommands.cpp
# check-all sources: app/commands/SketchCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/blend-curve-ends-sketch.mitcad-ui tools/ui-scripts/sketch-blend-curve.json
# check-all sources: tools/ui-scripts/blend-curve-ends-solid.mitcad-ui tools/ui-scripts/blend-curve-ends.json
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/BlendSides.cpp
# check-all sources: core/model/src/features/blend_curve.rs core/model/src/features/blend_surface.rs
# check-all sources: core/model/src/document/free_edge_projection.rs core/model-api/src/sketch_blend_edges.rs
# Blend Curve's ends marked as each input is picked (mitcad#3467, GitHub
# mitcad/Mitcad#1176), in the Floating and the Docked layout, each in the
# light and the dark theme (the view's background follows it):
#   - the Sketch tab's Blend Curve (tools/ui-scripts/blend-curve-ends-sketch.mitcad-ui
#     on tools/ui-scripts/sketch-blend-curve.json) and Solid's
#     (tools/ui-scripts/blend-curve-ends-solid.mitcad-ui on
#     tools/ui-scripts/blend-curve-ends.json): End 1 marked at the first
#     click before Curve 2 is picked, the provisional marker under the
#     pointer following the end a click takes, End 2 at its pick, a
#     cleared pick's marker gone, one curve at both ends (Sketch), an edge
#     of a placed component (Solid) and the ends of an edited Blend Curve;
#     open edges of two one-face surfaces as Solid's ends (mitcad#4096),
#     and Blend Surface between those surfaces with an open edge picked
#     per side and with both selected before it; open edges of a surface
#     as the Sketch tab's Curve 1 and Curve 2, projected into the sketch
#     with the blend (mitcad#4138);
#   - the required-pick prompt under the panel's title, logged above the
#     first input, following the picks.
# The first-pick pictures (blend-curve-<sketch|solid>-first-pick-<light|dark>.png
# per layout) are kept in MITCAD_UI_LOG_DIR when check-all gives one, else
# in build/; the dark one differs from the light one. Qt's GTK platform
# theme gives the palettes (QT_QPA_PLATFORMTHEME=gtk3), as in
# ui-boost-button-test.sh: the generic one ignores the colour scheme.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-blend-curve-ends-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-blend-curve-ends.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME MITCAD_TEST_COLOR_SCHEME
"$cli" run "$here/ui-scripts/sketch-blend-curve.json" --save "$work/sketch.mitcad" || exit 1
"$cli" run "$here/ui-scripts/blend-curve-ends.json" --save "$work/solid.mitcad" || exit 1
# The Sketch script enters the sketch by the timeline row, as
# ui-sketch-blend-curve-test.sh does.
sed "s/^ENTER_SKETCH$/dblclick-logged '^Timeline Sketch1 at '/" \
  "$here/ui-scripts/blend-curve-ends-sketch.mitcad-ui" > "$work/sketch.mitcad-ui"
cp "$here/ui-scripts/blend-curve-ends-solid.mitcad-ui" "$work/solid.mitcad-ui"
pictures=${MITCAD_UI_LOG_DIR:-$root/build}/ui-blend-curve-ends-pictures
mkdir -p "$pictures"
ui_start_display

# prompt_above description: each time the panel logged its places with the
# prompt, the prompt's place is above Curve 1's.
prompt_above() {
  awk '
    /^Panel Blend Curve prompt at [0-9]+,[0-9]+$/ { split($NF, p, ","); top = p[2]; next }
    /^Panel Blend Curve input curve1 at / && top != "" {
      split($7, q, ","); if (q[2] + 0 <= top + 0) bad = 1; seen = 1; top = "" }
    END { exit !(seen && !bad) }' "$UI_LOG" ||
    ui_fail "$1: the prompt not logged above Curve 1"
  echo "ok   $1: the prompt above the fields"
}

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  for part in sketch solid; do
    echo "=== $part, $layout"
    export MITCAD_TEST_WORK=$work/$layout-$part
    mkdir -p "$MITCAD_TEST_WORK"
    export MITCAD_TEST_INPUT=$work/$part.mitcad-ui
    ui_start_app --ui=qt --no-mcp "--chrome=$layout" --open "$work/$part.mitcad"
    for _ in $(seq 1 1200); do
      kill -0 "$UI_RUNNER" 2> /dev/null || break
      sleep 0.2
    done
    kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "blend curve ends driver timed out ($part, $layout)"; exit 1; }
    wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
    UI_RUNNER=""
    ui_expect_log 'TestDriver: done' "$part, $layout: the ends marked from the first pick on"
    prompt_above "$part, $layout"
    for theme in light dark; do
      [ -s "$MITCAD_TEST_WORK/blend-curve-$part-first-pick-$theme.png" ] ||
        ui_fail "no picture blend-curve-$part-first-pick-$theme.png ($layout)"
      cp "$MITCAD_TEST_WORK/blend-curve-$part-first-pick-$theme.png" \
        "$pictures/blend-curve-$part-first-pick-$layout-$theme.png"
    done
    cmp -s "$MITCAD_TEST_WORK/blend-curve-$part-first-pick-light.png" \
      "$MITCAD_TEST_WORK/blend-curve-$part-first-pick-dark.png" &&
      ui_fail "$part, $layout: the dark first-pick picture is the same as the light one"
    echo "ok   $part, $layout: the light and the dark picture differ"
  done
done
echo "ok   the pictures in $pictures"
ui_finish 'UI Blend Curve end markers'
