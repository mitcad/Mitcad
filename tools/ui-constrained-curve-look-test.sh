#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ConstrainedCurveLook.cpp
# check-all sources: app/view/ConstrainedCurveLook.hpp app/view/ViewController.cpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/constrained-curve-look.mitcad-ui tools/ui-scripts/sketch-halo-face.json
# The fully constrained curves' custom style (mitcad#3201, GitHub
# mitcad/Mitcad#746): Preferences › Sketch › Custom style for fully
# constrained curves with a color and a line width; the curves drawn in
# them without the automatic outline on a light and a dark background,
# finished, edited and through the bodies; a curve that gains or loses
# full constraint following; off, the automatic look back with the color
# and the width kept. Through the real UI, the input script
# tools/ui-scripts/constrained-curve-look.mitcad-ui (also run by the
# Windows and macOS tests) on tools/ui-scripts/sketch-halo-face.json. Then
# MitCad starts again on another design: the choice is kept.
# Runs at device pixel ratio 1 and again at 2 (UI_SCALE, QT_SCALE_FACTOR):
# the custom width is its logical pixels times the ratio. With
# QT_SCALE_FACTOR set and UI_SCALE 1 it runs once at that ratio, the screen
# in device pixels (tools/ui-constrained-curve-look-small-screen-test.sh).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-constrained-curve-look-test.sh
set -uo pipefail
if [ -z "${UI_SCALE:-}" ]; then
  UI_SCALE=1 bash "$0" "$@" || exit 1
  UI_SCALE=2 bash "$0" "$@"
  exit
fi
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
want_ratio=${QT_SCALE_FACTOR:-$UI_SCALE}
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-constrained-curve-look.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=30
export MITCAD_TEST_INPUT=$here/ui-scripts/constrained-curve-look.mitcad-ui
export MITCAD_TEST_PREFERENCES_DONE=Return # OK of the Preferences dialog
"$cli" run "$here/ui-scripts/sketch-halo-face.json" --save "$work/halo-face.mitcad" || exit 1
# The other design: a fully constrained circle (a fixed centre and a
# diameter) in a sketch on XY.
cat > "$work/other.json" << 'EOF'
[
  {"cmd": "sketch.create", "plane": "xy"},
  {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 20}
]
EOF
"$cli" run "$work/other.json" --save "$work/other.mitcad" || exit 1
echo "=== Device pixel ratio $want_ratio"
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/halo-face.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'constrained curve look driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Sketch constrained curves: automatic (color #209a48, line width normal kept); 2 curves ' \
  'automatic by default'
ui_expect_log 'Preferences: fully constrained curves custom, color #d02090, line width thick' 'the custom style saved'
ui_expect_log 'Preferences: fully constrained curves automatic (color #d02090, line width thick kept)' \
  'off, the color and the width kept'
ui_expect_log 'TestDriver: done' 'the custom style drawn finished, edited and through the bodies, off and on again'

# Each "Sketch constrained curves: ...; <n> curves <px> px (<logical> x
# ratio <r>) in <#rrggbb>, <n> outlined, ..." line: drawn at the logical
# width times this run's ratio; the custom ones 4 logical pixels in
# #d02090 without outlines, their copies through the bodies as wide.
lines=$(grep -E '^Sketch constrained curves: ' "$UI_LOG")
[ -n "$lines" ] || ui_fail 'no constrained curves line logged'
custom=0
while IFS= read -r line; do
  [ -n "$line" ] || continue
  if [[ $line =~ \;\ [0-9]+\ curves\ ([0-9.]+)\ px\ \(([0-9.]+)\ x\ ratio\ ([0-9.]+)\)\ in\ (#[0-9a-f]{6}),\ ([0-9]+)\ outlined,\ (.*)$ ]]; then
    drawn=${BASH_REMATCH[1]} logical=${BASH_REMATCH[2]} ratio=${BASH_REMATCH[3]}
    color=${BASH_REMATCH[4]} outlined=${BASH_REMATCH[5]} rest=${BASH_REMATCH[6]}
    awk -v d="$drawn" -v l="$logical" -v r="$ratio" -v s="$want_ratio" \
      'BEGIN { exit !((d - l * r) ^ 2 < 1e-6 && (r - s) ^ 2 < 1e-6) }' ||
      ui_fail "drawn $drawn px: not $logical x the ratio $want_ratio in '$line'"
    if [[ $line == 'Sketch constrained curves: custom, '* ]]; then
      [ "$logical" = 4 ] && [ "$color" = '#d02090' ] && [ "$outlined" = 0 ] ||
        ui_fail "the custom style not drawn as chosen: '$line'"
      if [[ $rest =~ ^[0-9]+\ through\ ([0-9.]+)\ px\ in\ (#[0-9a-f]{6})$ ]]; then
        [ "${BASH_REMATCH[1]}" = "$drawn" ] && [ "${BASH_REMATCH[2]}" = '#d02090' ] ||
          ui_fail "the copies through the bodies not in the custom style: '$line'"
      fi
      custom=$((custom + 1))
    else
      [ "$logical" = 2 ] || ui_fail "the automatic look not 2 logical pixels: '$line'"
    fi
  elif [[ $line != *'; none' ]]; then
    ui_fail "unexpected constrained curves line: $line"
  fi
done <<< "$lines"
[ "$custom" -gt 0 ] || ui_fail 'no custom constrained curves line logged'
echo "ok   the fully constrained curves drawn 4 px x $want_ratio in the custom style"

# MitCad again, on another design: the choice kept.
unset MITCAD_TEST_INPUT
ui_start_app --ui=qt --no-mcp --open "$work/other.mitcad"
UI_MARK=0
ui_expect_log 'Sketch constrained curves: custom, color #d02090, line width thick; 1 curves ' \
  'after a restart on another design, the custom style kept'
ui_stop_app
ui_finish "UI fully constrained curves' custom style at device pixel ratio $want_ratio"
