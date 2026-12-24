#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/render/RenderMode.cpp app/render/RenderWorkspace.cpp app/render/RenderImagePanel.cpp
# check-all sources: app/render/RenderClient.cpp app/render/RenderBatch.cpp app/render/RenderWorker.cpp tools/cli
# The output render's time does not depend on the live view's size
# (mitcad#5768, the measurement of mitcad#5741's rest, GitHub
# mitcad/Mitcad#1804, docs/rendering.md "Final render"): the report's case
# through the real UI, in the Render workspace (the Floating layout), on a
# red 60 x 40 x 20 mm block seen through a shot (so the image is the same
# whatever the view's size), its output 1920 x 1080 at 16 samples; the
# same at 3840 x 2160 is tools/ui-render-rest-timing-4k-test.sh, a test of
# the twice-daily category (tools/test-categories.tsv; mitcad#5989: its
# four renders took about 100 of the test's 163 s in a bundle check), which
# runs this script with RENDER_REST_SIZES=3840x2160:
#   - Each output size is rendered with a small view (a 1024 x 768
#     window) and with a large one (the window as large as the
#     3200 x 1800 screen), each time once the live view has its first
#     frame at that size (it still refines, as in the report). The output
#     worker's own seconds (`Render image done: ... in S s`) of the two
#     lie within 15 % of each other. Only when they do not is each view
#     rendered once more (the large one again, then the small one: the
#     order the test always rendered in before mitcad#5989), and the
#     small view's and the large view's times nearest each other are
#     compared: a render disturbed by the check's other tests then does
#     not decide, while a render slowed by the view's size leaves every
#     pair apart (the faster of each view's two was compared before, and
#     a small view's render in a quiet moment against the large view's in
#     a loaded one failed a bundle check at 16.7 %), and a
#     quiet run renders each size twice, not four times (mitcad#5989, the
#     test took 256 s, most of it the 4K renders).
#   - Each time the live view's worker stops before the output render
#     starts, and from then until the render is done no live worker starts
#     and the live view sends and renders nothing (no `Render view N`,
#     `Render live`, `Render scene N` or `Render worker ready` line); after
#     it the live worker starts again.
#   - On the CPU (the render device setting), and on the first GPU the
#     render worker lists when it lists one (else the GPU part is skipped
#     and the test says so).
# The times go to the output and to ui-render-rest-timing.txt (the 4K
# test's to ui-render-rest-timing-4k.txt) in MITCAD_UI_LOG_DIR (or build/),
# one line per device and size, for the ticket.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-render-rest-timing-test.sh

UI_APP=${UI_APP:-$(cd "$(dirname "$0")/.." && pwd)/build/dev/app/mitcad}
BUILD_DIR=$(cd "$(dirname "$UI_APP")/.." 2> /dev/null && pwd)
# A screen as large as the report's large view: the large view is the
# whole window on it.
export UI_SCREEN_WIDTH=${UI_SCREEN_WIDTH:-3200}
export UI_SCREEN_HEIGHT=${UI_SCREEN_HEIGHT:-1800}
source "$(dirname "$0")/ui-test-lib.sh"

ROOT=$(cd "$(dirname "$0")/.." && pwd)
CLI=${UI_CLI:-$BUILD_DIR/tools/cli/mitcad-cli}
WORKER=$(dirname "$UI_APP")/mitcad-render
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "$ROOT/build/ui-render-rest-timing.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
# The output sizes, "WIDTHxHEIGHT" separated by spaces: 1920 x 1080 here,
# 3840 x 2160 in the twice-daily 4K test (its own results file).
RENDER_REST_SIZES=${RENDER_REST_SIZES:-1920x1080}
RESULTS_NAME=$(basename "$0" .sh)
RESULTS_NAME=${RESULTS_NAME%-test}
RESULTS=${MITCAD_UI_LOG_DIR:-$ROOT/build}/$RESULTS_NAME.txt
mkdir -p "$(dirname "$RESULTS")"
: > "$RESULTS"
SCALE=${MITCAD_TEST_TIME_SCALE:-1}
SAMPLES=16
# The small view's window (the Render workspace's panels in place) and the
# limit the two views' times may differ by, in percent of the faster.
SMALL_WIDTH=1024
SMALL_HEIGHT=768
LIMIT=15
FAILURES=()

# design width height: the block and its shot, the output at that size.
design() {
  cat > "$WORK/block-$1x$2.json" << EOF
[
  {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
    "length": 60, "width": 40, "height": 20, "operation": "new_body"}},
  {"cmd": "set_body_appearance", "uid": "F1.b0", "appearance": "paint_red"},
  {"cmd": "add_render_shot", "name": "Hero", "eye": [180, -220, 140], "target": [30, 20, 10], "height": 110},
  {"cmd": "set_render_settings", "output": {"width": $1, "height": $2, "aspect": "fixed", "samples": $SAMPLES}}
]
EOF
  "$CLI" run "$WORK/block-$1x$2.json" --save "$WORK/block-$1x$2.mitcad" > "$WORK/cli.log" 2>&1 ||
    { cat "$WORK/cli.log"; ui_fail "mitcad-cli ($1 x $2)"; }
}

# expect_new_matching seconds regex description: a line matching the
# extended regular expression after the mark.
expect_new_matching() {
  for _ in $(seq 1 $(($1 * SCALE * 5))); do
    tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qE -- "$2" && { echo "ok   $3"; return; }
    ui_crashed && ui_fail "$3: the app crashed"
    sleep 0.2
  done
  ui_fail "$3: no line matching '$2' in the log"
}

# line_of regex: the number of the log's last line matching it.
line_of() { grep -nE -- "$1" "$UI_LOG" | tail -1 | cut -d: -f1; }

# set_device id: the render device of Preferences (render/device), in the
# settings' [render] group, which the app may have written meanwhile.
set_device() {
  mkdir -p "$UI_CONFIG/Mitcad"
  python3 -c '
import os, re, sys
path, device = sys.argv[1], sys.argv[2]
text = open(path).read() if os.path.exists(path) else ""
group = re.search(r"(?m)^\[render\]\n", text)
if not group:
    text += ("" if text.endswith("\n") or not text else "\n") + "[render]\ndevice=%s\n" % device
else:
    end = re.search(r"(?m)^\[", text[group.end():])
    body = text[group.end():group.end() + end.start()] if end else text[group.end():]
    if re.search(r"(?m)^device=", body):
        body = re.sub(r"(?m)^device=.*$", lambda _: "device=" + device, body)
    else:
        body = "device=%s\n" % device + body
    text = text[:group.end()] + body + (text[group.end() + end.start():] if end else "")
open(path, "w").write(text)' "$UI_CONFIG/Mitcad/Mitcad.conf" "$1" || ui_fail "the render device setting"
}

# live_frame since small|large: LIVE, the size ("W x H") of the newest view
# sent to the live worker after line `since` ("Render view N: perspective
# W x H"), once it is of the size asked for (small: no wider than the small
# window, large: at least two thirds of the screen's width) and the worker
# has shown its first frame ("Render view N: first frame", whose size is
# the renderer's reduced start resolution, not the view's); waited for.
live_frame() {
  local n="" w="" h="" fits
  for _ in $(seq 1 $((120 * SCALE * 5))); do
    read -r n w h < <(tail -n +$(($1 + 1)) "$UI_LOG" |
      sed -n 's/^Render view \([0-9]*\): \(perspective\|orthographic\) \([0-9]*\) x \([0-9]*\)$/\1 \3 \4/p' | tail -1)
    fits=0
    if [ -n "$w" ]; then
      case $2 in
      small) [ "$w" -le $((SMALL_WIDTH * UI_SCALE)) ] && fits=1 ;;
      large) [ "$w" -ge $((UI_SCREEN_WIDTH * UI_SCALE * 2 / 3)) ] && fits=1 ;;
      esac
    fi
    if [ "$fits" = 1 ] && tail -n +$(($1 + 1)) "$UI_LOG" | grep -qE "^Render view $n: first frame "; then
      LIVE="$w x $h"
      return
    fi
    ui_crashed && ui_fail "the $2 view: the app crashed"
    sleep 0.2
  done
  ui_fail "the live view rendered no frame at the $2 view's size (the last view sent: ${w:-none} x ${h:-none})"
}

# render_once label width height small|large: one output render with the
# view of that size; SECONDS_TAKEN, the output worker's seconds; LIVE, the
# live view's size. SINCE: the log line after which the live view's frame
# at the size counts (the last render's end).
render_once() {
  local label=$1 width=$2 height=$3 view=$4 rested started done_at ended during
  if [ "$view" = small ]; then
    xdotool windowsize "$UI_WINDOW" $((SMALL_WIDTH * UI_SCALE)) $((SMALL_HEIGHT * UI_SCALE))
  else
    xdotool windowsize "$UI_WINDOW" $((UI_SCREEN_WIDTH * UI_SCALE)) $((UI_SCREEN_HEIGHT * UI_SCALE))
  fi
  ui_sync
  eval "$(xdotool getwindowgeometry --shell "$UI_WINDOW")"
  live_frame "$SINCE" "$view"
  echo "ok   the live view renders at $LIVE ($label, the $view view)"
  ui_mark
  ui_step "Render ($label, $width x $height, the $view view)" ui_click_logged "Render workspace render"
  expect_new_matching 30 "^Rendered view rests during an output render: worker stopped \(pid [0-9]+\)" \
    "the output render stopped the live worker ($label, the $view view)"
  expect_new_matching 60 "^Render image started: $width x $height, $SAMPLES samples, png, Hero, 1 bodies" \
    "the output render started ($label, the $view view)"
  expect_new_matching 900 "^Render image done: $width x $height, $SAMPLES samples in [0-9.]+ s" \
    "the output render is done ($label, the $view view)"
  rested=$(line_of "^Rendered view rests during an output render: worker stopped")
  started=$(line_of "^Render image started: ")
  done_at=$(line_of "^Render image done: ")
  [ "$rested" -lt "$started" ] || ui_fail "the live worker stopped only after the output render started ($label)"
  # The rest ends as the render ends, just before its done line
  # (RenderImagePanel: setRendering(false), then the line).
  ended=$(tail -n +$((rested + 1)) "$UI_LOG" | grep -nE "^Rendered view rests no longer" | head -1 | cut -d: -f1)
  ended=$((rested + ${ended:-$((done_at - rested))}))
  [ "$ended" -gt "$started" ] || ui_fail "the rest ended before the output render started ($label)"
  # From the rest on no live worker starts and no view or scene is sent;
  # from the output render's start on the live view logs nothing at all
  # (before it, the stopped worker's last events may still be read).
  during=$( (
    sed -n "$((rested + 1)),$((ended - 1))p" "$UI_LOG" |
      grep -E "^(Render worker ready|Render view [0-9]+: (orthographic|perspective) |Render scene [0-9]+: )"
    sed -n "$((started + 1)),$((ended - 1))p" "$UI_LOG" | grep -E "^(Render view [0-9]+: |Render live: )"
  ) | head -3)
  [ -z "$during" ] || ui_fail "the live view did not rest during the output render ($label, the $view view): $during"
  echo "ok   the live view rested while the image rendered ($label, the $view view)"
  SECONDS_TAKEN=$(sed -n "${done_at}s/^Render image done: .* samples in \([0-9.]*\) s.*/\1/p" "$UI_LOG")
  [ -n "$SECONDS_TAKEN" ] || ui_fail "no seconds in the done line ($label)"
  expect_new_matching 60 "^Rendered view rests no longer: worker started" \
    "the live view renders again after the output render ($label, the $view view)"
  SINCE=$done_at
}

# percent_apart a b: how far apart two seconds are, in percent of the
# faster. The parentheses keep awk from reading `printf ..., lo > 0` as
# output redirection (mitcad#5783: the percent was empty and the check
# passed).
percent_apart() {
  awk -v a="$1" -v b="$2" \
    'BEGIN { lo = (a < b) ? a : b; hi = (a < b) ? b : a; printf "%.1f", (lo > 0 ? (hi - lo) / lo * 100 : 0) }'
}

# nearest_pair "small seconds" "large seconds": the small view's and the
# large view's time (one of each) nearest each other, in percent of the
# faster of the two, as "small large". A render slowed by the view's size
# leaves every pair apart; a render slowed by the check's other tests only
# its own (mitcad#5989: the fastest of each view, 8.87 s and 10.35 s, were
# 16.7 % apart in a bundle check while the last two, rendered one after
# the other, took 10.35 s and 10.21 s).
nearest_pair() {
  awk -v s="$1" -v l="$2" 'BEGIN {
    ns = split(s, a, " "); nl = split(l, b, " "); best = -1
    for (i = 1; i <= ns; i++) for (j = 1; j <= nl; j++) {
      lo = (a[i] < b[j]) ? a[i] : b[j]; hi = (a[i] < b[j]) ? b[j] : a[i]
      d = (lo > 0 ? (hi - lo) / lo : 1e9)
      if (best < 0 || d < best) { best = d; bs = a[i]; bl = b[j] }
    }
    if (best >= 0) print bs, bl }'
}

# measure label device width height: the renders of one output size on
# one device (two, or four when the first two are not within the limit),
# the result line and the 15 % check.
measure() {
  local label=$1 device=$2 width=$3 height=$4 small=() large=() small_view="" large_view="" view
  local design_file=$WORK/block-${width}x$height.mitcad best_small best_large apart line used
  echo "--- $label: $width x $height at $SAMPLES samples"
  set_device "$device"
  ui_start_app --chrome=floating --open "$design_file"
  ui_expect_log "Opened $design_file" "the block opened ($label)"
  ui_step "the Render workspace" ui_workspace RENDER
  ui_expect_log "Render workspace opened" "the Render workspace opened ($label)"
  UI_MARK=0
  expect_new_matching 60 "^Render worker ready" "the live worker is ready ($label)"
  used=$(grep -E "^Render device: " "$UI_LOG" | tail -1 | sed 's/^Render device: \([^;]*\).*/\1/')
  echo "     render device: ${used:-not logged}"
  ui_mark
  ui_step "the Output stage" ui_click_logged "Render stage Output"
  expect_new_matching 10 "^Render stage Output$" "the Output stage ($label)"
  ui_step "the shot Hero (Shots to Render)" ui_click_logged "Render output shot Hero"
  expect_new_matching 10 "^Render shot shot1 looked through" "the shot is the camera ($label)"
  SINCE=$UI_MARK
  # One render with each view; the large one and the small one again only
  # when those two are not within the limit (mitcad#5989).
  local views="small large" round
  for round in first again; do
    for view in $views; do
      render_once "$label" "$width" "$height" "$view"
      if [ "$view" = small ]; then
        small+=("$SECONDS_TAKEN")
        small_view=$LIVE
      else
        large+=("$SECONDS_TAKEN")
        large_view=$LIVE
      fi
    done
    read -r best_small best_large <<< "$(nearest_pair "${small[*]}" "${large[*]}")"
    apart=$(percent_apart "$best_small" "$best_large")
    [ "$round" = first ] || break
    if [[ $apart =~ ^[0-9]+(\.[0-9]+)?$ ]] && awk -v d="$apart" -v limit="$LIMIT" 'BEGIN { exit !(d + 0 <= limit + 0) }'; then
      break
    fi
    echo "note $label $width x $height: ${small[0]} s and ${large[0]} s, ${apart:-no} % apart: each view renders once more"
    views="large small"
  done
  ui_crashed && ui_fail "the app ended ($label)"
  ui_stop_app
  line="$label ($used), $width x $height, $SAMPLES samples: small view $small_view ${small[*]} s,"
  line+=" large view $large_view ${large[*]} s; nearest $best_small s and $best_large s, $apart % apart"
  echo "     $line"
  echo "$line" >> "$RESULTS"
  # The views must differ enough for the comparison to say anything.
  awk -v s="$small_view" -v l="$large_view" 'BEGIN {
    split(s, a, " x "); split(l, b, " x "); exit !(a[1] * a[2] > 0 && b[1] * b[2] >= 4 * a[1] * a[2]) }' ||
    FAILURES+=("$label $width x $height: the large view ($large_view) is not four times the small one ($small_view)")
  # An empty or non-numeric percent (an awk error, a missing time) fails:
  # awk would compare it as a string and pass.
  if ! [[ $apart =~ ^[0-9]+(\.[0-9]+)?$ ]]; then
    FAILURES+=("$label $width x $height: no percent between the views' times (got '$apart' from $best_small s and $best_large s)")
  elif awk -v d="$apart" -v limit="$LIMIT" 'BEGIN { exit !(d + 0 <= limit + 0) }'; then
    echo "ok   $label $width x $height: the output render takes as long with either view ($apart % apart)"
  else
    FAILURES+=("$label $width x $height: the output render's time depends on the view's size ($apart % apart, more than $LIMIT %)")
  fi
}

for size in $RENDER_REST_SIZES; do
  design "${size%x*}" "${size#*x}"
done

# The devices as the worker lists them: the first GPU, as the automatic
# choice takes it (RenderDevices.cpp's order).
"$WORKER" --list-devices > "$WORK/devices.json" || ui_fail "mitcad-render --list-devices"
GPU=$(python3 -c '
import json, sys
devices = json.load(open(sys.argv[1]))["devices"]
for kind in ("OPTIX", "CUDA", "HIP", "METAL", "ONEAPI"):
    for d in devices:
        if d["type"] == kind:
            print(d["id"])
            sys.exit(0)' "$WORK/devices.json")

ui_start_display
for size in $RENDER_REST_SIZES; do
  measure CPU cpu "${size%x*}" "${size#*x}"
done
if [ -n "$GPU" ]; then
  for size in $RENDER_REST_SIZES; do
    measure GPU "$GPU" "${size%x*}" "${size#*x}"
  done
else
  echo "skip the GPU: the render worker lists none"
  echo "GPU: skipped, the render worker lists none" >> "$RESULTS"
fi

echo "--- The times (also in $RESULTS)"
cat "$RESULTS"
if [ "${#FAILURES[@]}" -gt 0 ]; then
  printf '     %s\n' "${FAILURES[@]}"
  ui_fail "${FAILURES[0]}"
fi

ui_finish "UI render rest timing"
