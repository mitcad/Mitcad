#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/ViewPaintLayer.cpp app/view/ViewPaintLayer.hpp
# check-all sources: app/view/PictureTiles.hpp app/sketch/SketchOverlay.cpp app/sketch/SketchController.cpp
# check-all sources: app/framework/TestDriverPointerFrames.cpp tools/ui-scripts/sketch-frame-rate.mitcad-ui
# check-all sources: tools/ui-scripts/pointer-frames.json tools/cli
# Sketch mode keeps the 3D view's frame rate (mitcad#8170, GitHub
# mitcad/Mitcad#2181): the same orbit of a simple design in a large view before
# a sketch is opened, while it is edited and after it is finished. The time from
# one presented frame to the next (not the frames asked for) is compared within
# the run, for a software renderer has a rate of its own: of three orbits of
# each kind the middle one, for single orbits differed by up to 1.48 times with
# nothing slower in the application. Three more orbits with every frame held
# back must be told as a slowdown. In sketch mode the overlay sends a small part
# of the view's pixels, not all of them at each step
# of the camera. Then the pointer crosses the sketch with the Line tool: every
# frame shows the newest move, and it rests on the point it snaps to. An idle
# sketch presents no frame. The steps are in
# tools/ui-scripts/sketch-frame-rate.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-frame-rate-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
# The view at its own size: the overlay's pixels are what sketch mode adds.
UI_VIEW_SAMPLES=${UI_VIEW_SAMPLES:-off}
UI_SCREEN_WIDTH=2560
UI_SCREEN_HEIGHT=1440
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-frame-rate.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

# kept BEFORE DURING AFTER: whether the milliseconds between frames before, in
# and after sketch mode are all there and the longest is at most half as many
# again as the shortest: also a slowdown that stays after sketch mode fails.
kept() {
  awk -v before="$1" -v during="$2" -v after="$3" 'BEGIN {
    least = most = before + 0
    if (during + 0 < least) least = during + 0
    if (during + 0 > most) most = during + 0
    if (after + 0 < least) least = after + 0
    if (after + 0 > most) most = after + 0
    exit !(least > 0 && most <= 1.5 * least)
  }'
}
# middle MS MS MS: the middle one of a phase's three orbits, so that a load of
# the machine during one of them does not count, and a slowdown that stays does;
# 0 unless all three have a time.
middle() {
  printf '%s\n' "$@" | LC_ALL=C sort -n |
    awk '{ ms[NR] = $1 } END { print (NR == 3 && ms[1] + 0 > 0 ? ms[2] : 0) }'
}
# The report: 144 frames a second, 30 in sketch mode, 144 again. Then a slowdown
# that stays, one that begins as sketch mode ends, and an orbit without a time.
if kept 6.94 33.3 6.94 || kept 6.94 33.3 33.3 || kept 6.94 6.94 33.3 || kept 6.94 6.94 0 ||
  ! kept 6.94 6.94 6.94; then
  ui_fail 'the comparison does not tell the reported rates apart'
  exit 1
fi
# One slow orbit, two of them, one without a time and one missing.
if [ "$(middle 42.69 6.94 7.1) $(middle 33.3 6.94 33.3) $(middle 6.94 0 6.94) $(middle 6.94 6.94)" != '7.1 33.3 0 0' ]; then
  ui_fail 'the middle of three orbits is wrong'
  exit 1
fi

export MITCAD_LOG_TIMING=1
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-frame-rate.mitcad-ui
"$cli" run "$here/ui-scripts/pointer-frames.json" --save "$work/simple.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/simple.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { grep -n 'TestDriver' "$UI_LOG" | tail -20 >&2; ui_fail 'the driver failed'; exit 1; }
ui_expect_log 'TestDriver: done' 'the frames follow the pointer, and an idle sketch comes to rest'

grep '^TestDriver: pointer-frames ' "$UI_LOG" | sed 's/^/     /'
# The orbits in the order of the script: three before, then in and after sketch
# mode by turns, then three with every frame held back.
read -ra ms <<< "$(sed -nE 's/^TestDriver: pointer-frames orbit: .*, a frame every ([0-9.]+) ms$/\1/p' "$UI_LOG" | tr '\n' ' ')"
[ "${#ms[@]}" -eq 12 ] || { ui_fail "${#ms[@]} orbits with a time, not 12"; exit 1; }
before=$(middle "${ms[@]:0:3}")
during=$(middle "${ms[3]}" "${ms[5]}" "${ms[7]}")
after=$(middle "${ms[4]}" "${ms[6]}" "${ms[8]}")
held=$(middle "${ms[@]:9:3}")
if kept "$before" "$during" "$after"; then
  echo "ok   a frame every $before ms before, $during ms in and $after ms after sketch mode"
else
  ui_fail "a frame every $before ms before, $during ms in and $after ms after sketch mode"
fi
# A slowdown put in on purpose after sketch mode must not pass.
if [ "$held" = 0 ] || kept "$before" "$during" "$held"; then
  ui_fail "frames held back after sketch mode, one every $held ms, pass as no slowdown"
else
  echo "ok   frames held back after sketch mode, one every $held ms, are told as a slowdown"
fi

# "Timing view paint layer upload: 0.21 ms, sketch overlay 2400 x 1200 BGRA,
# 65536 of 2880000 pixels in 4 area(s), texture updated in part"; a whole
# picture has no "<n> of <m> pixels".
read -r uploads sent all <<< "$(awk '
  /^Timing view paint layer upload: .*, sketch overlay / {
    for (i = 2; i < NF; ++i) if ($i == "x") pixels = $(i - 1) * $(i + 1)
    part = pixels
    for (i = 2; i < NF; ++i) if ($i == "of") part = $(i - 1)
    ++uploads; sent += part; all += pixels
  }
  END { printf "%d %.0f %.0f\n", uploads, sent, all }' "$UI_LOG")"
if [ "$uploads" -ge 8 ] && [ $((sent * 3)) -lt "$all" ]; then
  echo "ok   $uploads uploads of the sketch overlay sent $sent of $all pixels"
else
  ui_fail "$uploads uploads of the sketch overlay sent $sent of $all pixels, not under a third"
fi
ui_finish 'UI frame rate in sketch mode'
