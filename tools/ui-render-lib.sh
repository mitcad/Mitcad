# SPDX-License-Identifier: MIT
# What the rendered view's UI tests share: the wait for the end of a render
# and how bright the frame is that the view shows. Sourced after
# tools/ui-test-lib.sh, with MITCAD_RENDER_SAMPLES set.
#
#   render_done DESCRIPTION [SECONDS]
#       waits (90 s at most, or SECONDS) until the view shows the last frame
#       of what the worker renders now: the denoised one of all samples.
#   render_brightness
#       prints the brightness (0 to 1) of what that frame covers and its
#       pixels, or nothing when the app did not log them.

# render_shown: whether the log's last render has come to its last frame.
# A render ends with one denoised frame of all samples ("Render frame view V
# WxH samples N denoised covers ..."); no other frame follows it until the
# view, the environment or the scene changes. A frame counts only after the
# last such change: a scene, once the worker has applied it, and only when
# it changed something (else nothing is rendered again).
render_shown() {
  awk -v samples="$MITCAD_RENDER_SAMPLES" '
    /^Rendered view on/ || /^Render worker ready/ { sent = 0; applied = 0; shown = 0 }
    /^Render environment / { shown = 0 }
    /^Render view [0-9]+: [a-z]+ [0-9]+ x [0-9]+$/ { shown = 0 }
    /^Render scene [0-9]+: / { sent = $3 + 0; applied = 0 }
    /^Render scene [0-9]+ applied in / {
      if ($3 + 0 == sent) applied = 1
      if (!/; added -; changed -; moved -; removed -;/) shown = 0
    }
    /^Render frame view / && $7 == samples && $8 == "denoised" { shown = 1 }
    END { exit !(applied && shown) }' "$UI_LOG"
}

render_done() {
  local end=$((SECONDS + ${2:-90}))
  until render_shown; do
    ui_crashed && ui_fail "$1: the app crashed"
    [ "$SECONDS" -lt "$end" ] ||
      ui_fail "$1: no denoised frame of $MITCAD_RENDER_SAMPLES samples shown: $(grep '^Render ' "$UI_LOG" | tail -1)"
    sleep 0.1
  done
  echo "ok   $1"
}

# The app logs the brightness right after the frame's own line.
render_brightness() {
  local i line
  for i in $(seq 1 50); do
    line=$(awk '/^Render frame view / { line = "" } /^Render brightness view / { line = $0 } END { print line }' "$UI_LOG")
    [ -n "$line" ] && break
    sleep 0.1
  done
  sed -n 's/^Render brightness .*: \([0-9.]*\) over \([0-9]*\) pixels$/\1 \2/p' <<< "$line"
}
