#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchOverlay.cpp app/sketch/SketchOverlay.hpp app/sketch/SketchReadouts.cpp app/sketch/SketchReadouts.hpp
# check-all sources: app/framework/AppTheme.cpp app/framework/Theme.cpp app/framework/UiSizes.cpp app/view/ViewController.cpp app/OcctViewer.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-readout-theme.mitcad-ui tools/ui-scripts/sketch-viewport-size.json
# All three readouts repaint with the app theme while the sketch stays
# open, over an explicitly chosen opposite view background (mitcad#4543).
# Compare their left edges and widths with a long name and the Perspective
# label in both layouts, including the Docked layout at 150% text size.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build" "$XDG_CONFIG_HOME/Mitcad"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-readout-theme.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-readout-theme.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-viewport-size.json" --save "$work/readouts.mitcad" || exit 1
ui_start_display

run() {
  local layout=$1 text_size=$2 badge size badge_x badge_width pointer_x pointer_width
  ui_instance "$layout"
  printf '[appearance]\ntheme=light\ntextSize=%s\n\n[sketch]\nshowViewportSize=true\n' "$text_size" \
    > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
  export MITCAD_TEST_READOUT_TEXT_SIZE=$text_size
  ui_start_app --ui=qt --no-mcp --chrome="$layout" --open "$work/readouts.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$layout: the sketch readout driver timed out"
  wait "$UI_RUNNER" || ui_fail "$layout: the sketch readout driver failed"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$layout: Light, Dark and Light repaint all three readouts in sketch mode"

  badge=$(grep "^Sketch badge 'Long sketch name for the shared readout width:" "$UI_LOG" | tail -1)
  size=$(grep "^Sketch viewport size '.* at the target depth' at " "$UI_LOG" | tail -1)
  local badge_rect=' at (-?[0-9]+),-?[0-9]+ ([0-9]+)x[0-9]+, pointer place (-?[0-9]+),-?[0-9]+ ([0-9]+)x[0-9]+, view '
  local size_rect=' at (-?[0-9]+),-?[0-9]+ ([0-9]+)x([0-9]+), extent '
  [[ $badge =~ $badge_rect ]] || ui_fail "$layout: no badge and pointer placement: $badge"
  badge_x=${BASH_REMATCH[1]} badge_width=${BASH_REMATCH[2]}
  pointer_x=${BASH_REMATCH[3]} pointer_width=${BASH_REMATCH[4]}
  [[ $size =~ $size_rect ]] || ui_fail "$layout: no Perspective viewport size placement: $size"
  [[ $badge_x = "$pointer_x" && $badge_x = "${BASH_REMATCH[1]}" &&
    $badge_width = "$pointer_width" && $badge_width = "${BASH_REMATCH[2]}" ]] ||
    ui_fail "$layout: the readout rows do not align: $badge / $size"
  row_height=${BASH_REMATCH[3]}
  echo "ok   $layout at $text_size%: all three rows $badge_width px wide from x $badge_x"
}

run floating 100
normal_height=$row_height
if ui_layout_part docked; then
  run docked 150
  [ "$normal_height" -lt "$row_height" ] ||
    ui_fail "the readout rows did not grow at 150% text size ($normal_height to $row_height px)"
fi
ui_finish 'UI sketch readout theme'
