#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewCube.cpp app/view/ViewCube.hpp
# check-all sources: app/view/ViewLighting.cpp app/view/ViewLighting.hpp app/framework/TestDriverViewPixels.cpp
# check-all sources: tools/ui-scripts/cube-own-lights.mitcad-ui
# The orientation cube keeps lights of its own (mitcad#5368, GitHub
# mitcad/Mitcad#1713): whatever Preferences > Display > Light sources holds,
# its faces, edges and corner show the colours they show with the default
# lights. Through the real UI, the input script
# tools/ui-scripts/cube-own-lights.mitcad-ui on a new design, in the light
# and the dark theme, each started three times with Light sources saved:
#   default  the default lights (nothing saved);
#   off      Main light, Backlight and Fill light off, Ambient light 0 %;
#   red      all four lights red at 100 %;
# and in the dark theme once more with Brightness in Dark at 100 % (its
# default is 75 %). The view's own pixel at three faces, three edges and the
# corner, in the Glass and the Plain style, must be the same in the off and
# the red runs as in the default one (each channel within 2 steps of 255),
# and Brightness in Dark at 100 % must still brighten most of these parts
# (it dims the cube as it dims the bodies). Before mitcad#5368 the cube
# took the view's lights: black with the lights off, red with red ones.
# The off and red runs log their lights
# ("View lighting: ..."): the view itself takes them.
# The view's pictures are kept in build/ui-cube-own-lights/ (overwritten by
# the next run).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cube-own-lights-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_cleanup' EXIT
work=$root/build/ui-cube-own-lights
mkdir -p "$work"
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50 MITCAD_LOG_ORIENTATION_CUBE=1
export MITCAD_TEST_INPUT=$here/ui-scripts/cube-own-lights.mitcad-ui
ui_start_display
mkdir -p "$UI_CONFIG/Mitcad"

# The parts the input script reads, in its order.
parts="glass-front glass-right glass-top glass-front-top glass-right-top glass-front-right glass-corner"
parts="$parts plain-front plain-right plain-top plain-front-top plain-right-top plain-front-right plain-corner"

# Light sources as the settings keep them (view/lights/..., ViewLighting::save).
lights_off='lights\main\on=false
lights\back\on=false
lights\fill\on=false
lights\ambient\intensity=0
'
lights_red=''
for light in main back fill ambient; do
  lights_red+="lights\\$light\\color=\"#ff0000\"
lights\\$light\\intensity=100
"
done

# run_look name theme view-settings [expected log [what it shows]]: the
# input script with these settings, until its end; its pixels into
# $work/<name>.colors.
run_look() {
  echo "--- $1"
  printf '[appearance]\ntheme=%s\n\n[view]\n%s\n' "$2" "$3" > "$UI_CONFIG/Mitcad/Mitcad.conf"
  export MITCAD_CUBE_LIGHTS_RUN=$1
  ui_start_app --ui=qt --no-mcp --chrome=floating
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the cube's lights driver timed out ($1)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log "Theme: $2 (preference" "$1: the $2 theme is taken"
  [ $# -lt 4 ] || ui_expect_log "$4" "$1: ${5:-the view takes Light sources}"
  ui_expect_log 'TestDriver: done' "$1: the cube's pixels read"
  grep -o 'TestDriver: view pixel #[0-9a-f]\{6\}' "$UI_LOG" | sed 's/.*#/#/' > "$work/$1.colors"
  local count
  count=$(wc -l < "$work/$1.colors")
  [ "$count" -eq 14 ] || { ui_fail "$1: $count of the cube's 14 pixels read"; exit 1; }
}

# compare name wanted-name same|brighter: each part's pixel of run <name>
# against run <wanted-name>'s.
compare() {
  local verdict
  verdict=$(python3 -I -c '
import sys
names = sys.argv[4].split()
seen = [line.strip() for line in open(sys.argv[1])]
wanted = [line.strip() for line in open(sys.argv[2])]
rgb = lambda text: [int(text[i:i + 2], 16) for i in (1, 3, 5)]
off = []
for name, a, b in zip(names, seen, wanted):
    if sys.argv[3] == "same":
        if max(abs(x - y) for x, y in zip(rgb(a), rgb(b))) > 2:
            off.append("%s %s, wanted %s" % (name, a, b))
    elif sum(rgb(a)) <= sum(rgb(b)):
        off.append("%s %s, not brighter than %s" % (name, a, b))
if sys.argv[3] == "brighter" and len(off) * 2 <= len(names):
    off = []
print("; ".join(off) if off else "ok")' "$work/$1.colors" "$work/$2.colors" "$3" "$parts")
  [ "$verdict" = ok ] || ui_fail "$1 against $2: $verdict"
  echo "ok   $1: the cube's pixels $3 as in $2"
}

for theme in light dark; do
  if [ "$theme" = dark ]; then
    run_look dark-default dark '' 'View shaded brightness: 75%' "lit at Brightness in Dark's default"
  else
    run_look light-default light ''
  fi
  # The lights as the view logs them (fixed text: ui_expect_log).
  run_look "$theme-off" "$theme" "$lights_off" \
    'View lighting: main off -45° 30° #ffffff 65%, back off 165° 40° #ffffff 30%, fill off 60° -10° #ffffff 25%, ambient #ffffff 0%'
  run_look "$theme-red" "$theme" "$lights_red" \
    'View lighting: main on -45° 30° #ff0000 100%, back on 165° 40° #ff0000 100%, fill on 60° -10° #ff0000 100%, ambient #ff0000 100%'
  compare "$theme-off" "$theme-default" same
  compare "$theme-red" "$theme-default" same
done
# Brightness in Dark still dims the cube: at 100 % most of its parts are
# brighter than at the default 75 %.
run_look dark-full-brightness dark 'darkShadedBrightness=100'
compare dark-full-brightness dark-default brighter
ui_finish 'UI orientation cube own lights'
