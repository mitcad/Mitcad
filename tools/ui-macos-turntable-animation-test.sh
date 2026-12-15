#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/TurntableAnimation.cpp app/view/TurntableDialog.cpp app/view/TurntableExport.cpp
# check-all sources: app/MainWindowTurntable.cpp app/MainWindowExplode.cpp app/view/Snapshot.cpp app/render/ShownScene.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/turntable-animation.mitcad-ui tools/ui-scripts/turntable-animation.json
# Export Turntable of an exploded view and a motion study (mitcad#3840): the
# shared input script tools/ui-scripts/turntable-animation.mitcad-ui of
# tools/ui-turntable-animation-test.sh in the Qt frontend. A 3-step exploded
# view in the view's style (24 frames) and rendered with the camera turning
# and the framing following the parts (6 frames), a motion study in the
# view's style (21 frames) and rendered (5 frames), the design as it was
# after each; with an FFmpeg program (on the PATH, or Homebrew's or
# MacPorts') also the MP4 videos, their containers read back and, with
# ffprobe, decoded here.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-turntable-animation-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=600
export MITCAD_TEST_WORK=$UI_OUT/files
# An empty folder each run (mitcad#2611): an earlier run's frames make Export
# ask to replace them, and the script waits for a line that never comes.
rm -rf -- "${MITCAD_TEST_WORK:?}"
mkdir -p "$MITCAD_TEST_WORK"
ffmpeg=$(command -v ffmpeg || true)
for folder in /opt/homebrew/bin /usr/local/bin /opt/local/bin; do
  if [ -z "$ffmpeg" ] && [ -x "$folder/ffmpeg" ]; then
    ffmpeg=$folder/ffmpeg
  fi
done
if [ -n "$ffmpeg" ]; then
  export MITCAD_FFMPEG=$ffmpeg TURNTABLE_OUTPUT='MP4 video and PNG frames' TURNTABLE_EXT=.mp4
else
  echo 'note: no ffmpeg: the PNG frames only'
  export TURNTABLE_OUTPUT='PNG frames' TURNTABLE_EXT=-frames
fi
"$cli" run "$here/ui-scripts/turntable-animation.json" --save "$MITCAD_TEST_WORK/turntable-animation.mitcad" || exit 1
MITCAD_TEST_INPUT=$here/ui-scripts/turntable-animation.mitcad-ui MITCAD_TEST_STEP_MS=100 \
  ui_run_app turntable-animation --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/turntable-animation.mitcad"
ui_expect_log 'Turntable frame 12 of 24: explode Explode1 at 1[.]43 s' 'the exploded view under way in its middle frame'
ui_expect_log 'explode-frames: 24 frames, 320 x 240' 'the exploded view: 24 frames'
ui_expect_log 'explode-rendered-frames: 6 frames, 160 x 120' 'the rendered exploded view: 6 frames'
ui_expect_log 'study-frames: 21 frames, 320 x 240' 'the motion study: 21 frames'
ui_expect_log 'study-rendered-frames: 5 frames, 160 x 120' 'the rendered motion study: 5 frames'
ui_expect_log 'explode-back-frames: 16 frames, 120 x 160' 'the out-and-back exploded view following the parts: 16 frames'
ui_expect_log 'study-back-rendered-frames: 11 frames, 160 x 120' 'the out-and-back motion study following the parts: 11 frames'
if [ -n "$ffmpeg" ]; then
  probe=$(dirname "$ffmpeg")/ffprobe
  for video in explode:24:320:240 explode-rendered:6:160:120 study:21:320:240 study-rendered:5:160:120 \
      explode-back:16:120:160 study-back-rendered:11:160:120; do
    IFS=: read -r name frames width height <<< "$video"
    ui_expect_log "$name[.]mp4: $frames frames, $width x $height" "the video $name.mp4: $frames frames of $width x $height"
    if [ -x "$probe" ]; then
      info=$("$probe" -v error -select_streams v:0 -count_frames \
        -show_entries stream=nb_read_frames,width,height -of default=nw=1 "$MITCAD_TEST_WORK/$name.mp4")
      for want in "width=$width" "height=$height" "nb_read_frames=$frames"; do
        printf '%s\n' "$info" | grep -qx -- "$want" || ui_fail "$name.mp4 plays: $want not in ffprobe's answer: $info"
      done
    fi
  done
fi
ui_expect_log '^TestDriver: done' 'Export Turntable of an exploded view and a motion study (mitcad#3840): every step of the script'
ui_expect_no_log 'TestDriver: FAIL' 'no failed step'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt Export Turntable of an exploded view and a motion study (mitcad#3840)'
