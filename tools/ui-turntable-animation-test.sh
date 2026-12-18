#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/TurntableAnimation.cpp app/view/TurntableDialog.cpp app/view/TurntableExport.cpp app/view/TurntablePreviewView.cpp
# check-all sources: app/MainWindowTurntable.cpp app/MainWindowExplode.cpp app/view/Snapshot.cpp app/render/ShownScene.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/turntable-animation.mitcad-ui tools/ui-scripts/turntable-animation.json
# Export Turntable of an exploded view and a motion study (mitcad#3840,
# GitHub mitcad/Mitcad#1265) through the real UI: the shared input script
# tools/ui-scripts/turntable-animation.mitcad-ui (also run by
# tools/ui-windows-turntable-animation-test.ps1 and
# tools/ui-macos-turntable-animation-test.sh) on the assembly that mitcad-cli
# makes (tools/ui-scripts/turntable-animation.json): a 3-step exploded view
# in the view's style (24 frames from assembled to exploded) and rendered
# with the camera turning and the framing following the parts (6 frames),
# and a motion study in the view's style (21 frames, steps 0 to 20) and
# rendered (5 frames); after each the design is as it was. With an FFmpeg
# program each round also writes an MP4 video, whose container the app
# reads back and which ffprobe decodes here. Without FFmpeg the frames only.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-turntable-animation-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-turntable-animation.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/turntable-animation.mitcad-ui
ffmpeg=$(command -v ffmpeg || true)
if [ -n "$ffmpeg" ]; then
  export MITCAD_FFMPEG=$ffmpeg TURNTABLE_OUTPUT='MP4 video and PNG frames' TURNTABLE_EXT=.mp4
else
  echo 'note: no ffmpeg on the PATH: the PNG frames only'
  export TURNTABLE_OUTPUT='PNG frames' TURNTABLE_EXT=-frames
fi
design=$work/turntable-animation.mitcad
"$cli" run "$here/ui-scripts/turntable-animation.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'turntable animation driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Turntable frame 12 of 24: explode Explode1 at 1.43 s' 'the exploded view under way in its middle frame'
ui_expect_log 'explode-frames: 24 frames, 320 x 240' 'the exploded view: 24 frames'
ui_expect_log 'explode-rendered-frames: 6 frames, 160 x 120' 'the rendered exploded view: 6 frames'
ui_expect_log 'study-frames: 21 frames, 320 x 240' 'the motion study: 21 frames'
ui_expect_log 'study-rendered-frames: 5 frames, 160 x 120' 'the rendered motion study: 5 frames'
ui_expect_log 'explode-back-frames: 16 frames, 120 x 160' 'the out-and-back exploded view following the parts: 16 frames'
ui_expect_log 'study-back-rendered-frames: 11 frames, 160 x 120' 'the out-and-back motion study following the parts: 11 frames'
if [ -n "$ffmpeg" ]; then
  probe=$(command -v ffprobe || true)
  for video in explode:24:320:240 explode-rendered:6:160:120 study:21:320:240 study-rendered:5:160:120 \
      explode-back:16:120:160 study-back-rendered:11:160:120; do
    IFS=: read -r name frames width height <<< "$video"
    ui_expect_log "$name.mp4: $frames frames, $width x $height" "the video $name.mp4: $frames frames of $width x $height"
    if [ -n "$probe" ]; then
      info=$("$probe" -v error -select_streams v:0 -count_frames \
        -show_entries stream=nb_read_frames,width,height -of default=nw=1 "$work/$name.mp4")
      for want in "width=$width" "height=$height" "nb_read_frames=$frames"; do
        grep -qx -- "$want" <<< "$info" || ui_fail "$name.mp4 plays: $want not in ffprobe's answer: $info"
      done
      echo "ok   $name.mp4 plays: ffprobe decodes $frames frames of $width x $height"
    fi
  done
  [ -n "$probe" ] || echo 'note: no ffprobe: the videos read by their containers only'
fi
ui_expect_log 'TestDriver: done' 'Export Turntable of an exploded view and a motion study (mitcad#3840): every step of the script'
ui_finish 'UI turntable animation'
