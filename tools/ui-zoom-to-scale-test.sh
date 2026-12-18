#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/ZoomToScale.cpp app/view/ZoomToScale.hpp app/view/ScreenScale.cpp app/view/ScreenScale.hpp
# check-all sources: app/view/ViewController.cpp app/view/PreferencesRestore.cpp app/OcctViewer.cpp app/OcctViewer.hpp
# check-all sources: tools/ui-scripts/zoom-to-scale.mitcad-ui tools/ui-scripts/sketch-viewport-size.json tools/cli
# View › Zoom to Scale… (mitcad#5164, GitHub mitcad/Mitcad#1691) through the
# real UI, on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-viewport-size.json: Sketch1 with a 100 x 50 mm
# rectangle). First start, Floating, a fresh profile
# (tools/ui-scripts/zoom-to-scale.mitcad-ui): in the sketch editor 1:1, 2:1
# and 1:2 from the system's density, 1:1 after a calibration made from the
# dialog (the nominal 100 mm line measured 200 mm), 1:1 after Preferences ›
# Display cleared it, and in the 3D view in perspective 1:1. Here: every
# zoom's logged view height in mm times the density times the scale is the
# view's height in device pixels (its width likewise), so that a length of
# the design spans the scale times that length on the screen; the
# calibration's density is the line's pixels over 200 mm, and the zoom after
# it used it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-zoom-to-scale-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-zoom-to-scale.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
"$cli" run "$here/ui-scripts/sketch-viewport-size.json" --save "$work/size.mitcad" || exit 1
ui_start_display

export MITCAD_TEST_INPUT=$here/ui-scripts/zoom-to-scale.mitcad-ui
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/size.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "zoom to scale driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'Preferences: screen calibrations none' 'the calibration cleared in Preferences › Display'
ui_expect_log 'TestDriver: done' 'Zoom to Scale in the sketch editor and the 3D view, calibrated and from the system'

# Each zoom: "<a>:<b> <px/mm> <source> <W mm> <H mm> <W px> <H px>".
mapfile -t ZOOMS < <(grep '^Zoom to scale [0-9.]*:[0-9.]*: ' "$UI_LOG" |
  sed -n 's/^Zoom to scale \([0-9.]*\):\([0-9.]*\): \([0-9.]*\) px\/mm (\([a-z]*\)), view \([0-9.]*\) x \([0-9.]*\) mm, \([0-9]*\) x \([0-9]*\) px on .*/\1 \2 \3 \4 \5 \6 \7 \8/p')
[ "${#ZOOMS[@]}" = 6 ] || ui_fail "6 zooms expected, ${#ZOOMS[@]} logged: $(grep '^Zoom to scale ' "$UI_LOG")"
expected=("1 1 system" "2 1 system" "1 2 system" "1 1 calibrated" "1 1 system" "1 1 system")
for i in "${!ZOOMS[@]}"; do
  read -r a b density source width height wide high <<< "${ZOOMS[$i]}"
  [ "$a $b $source" = "${expected[$i]}" ] || ui_fail "zoom $((i + 1)) is $a:$b ($source), ${expected[$i]} expected"
  # The view's mm on the screen: its pixels over the density; at the scale,
  # the model's mm shown are those over the scale (the heights are logged to
  # 0.01 mm: a half pixel and a part in a thousand).
  awk -v a="$a" -v b="$b" -v p="$density" -v w="$width" -v h="$height" -v W="$wide" -v H="$high" 'BEGIN {
    s = a / b; dh = h * p * s - H; dw = w * p * s - W
    if (dh < 0) dh = -dh
    if (dw < 0) dw = -dw
    exit !(dh <= 0.5 + H * 0.001 && dw <= 0.5 + W * 0.001)
  }' || ui_fail "zoom $((i + 1)) $a:$b: $width x $height mm at $density px/mm is not $wide x $high px on the screen"
  echo "ok   zoom $((i + 1)) $a:$b ($source): $width x $height mm at $density px/mm on $wide x $high px"
done
# The calibration: the line's pixels over the 200 mm measured, used by the
# zoom after it; the system's density drew the line at 100 mm.
opened=$(grep '^Screen calibration dialog opened .*(system), line [0-9]* px$' "$UI_LOG" | head -1)
system=$(sed -n 's/.*: \([0-9.]*\) px\/mm (system), line [0-9]* px$/\1/p' <<< "$opened")
pixels=$(sed -n 's/.*, line \([0-9]*\) px$/\1/p' <<< "$opened")
calibrated=$(grep '^Screen calibration .*: [0-9.]* px/mm$' "$UI_LOG" | grep -v ' dialog opened ' | head -1 |
  sed -n 's/.*: \([0-9.]*\) px\/mm$/\1/p')
[ -n "$system" ] && [ -n "$pixels" ] && [ -n "$calibrated" ] || ui_fail "no calibration logged"
read -r _ _ used _ <<< "${ZOOMS[3]}"
read -r _ _ first _ <<< "${ZOOMS[0]}"
awk -v s="$system" -v n="$pixels" -v c="$calibrated" -v u="$used" -v f="$first" 'BEGIN {
  d1 = n - s * 100; d2 = c - n / 200; d3 = u - c; d4 = f - s
  if (d1 < 0) d1 = -d1
  if (d2 < 0) d2 = -d2
  if (d3 < 0) d3 = -d3
  if (d4 < 0) d4 = -d4
  exit !(d1 <= 0.5 && d2 <= 0.0001 && d3 <= 0.0001 && d4 <= 0.0001)
}' || ui_fail "calibration: line $pixels px at $system px/mm, $calibrated px/mm stored, $used px/mm used, $first px/mm from the system"
echo "ok   calibrated: the $pixels px line measured 200 mm, $calibrated px/mm (the system's $system)"
ui_finish 'UI zoom to scale'
