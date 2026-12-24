#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# A failure of a Linux UI test library helper inside a command substitution
# ends the test at its own step (mitcad#3688; the ctest repo.ui-test-fail).
# ui_click_pick called ui_pick_at inside `$(...)`: when no pick place was
# logged, ui_pick_at's ui_fail ended only that subshell, its FAIL line went
# to xdotool as words, and the test went on as if the pick had worked, to
# fail later at an unrelated step. Checked without the app: small scripts
# source the library (tools/ui-test-lib.sh) with stand-ins for xdotool (which
# notes its arguments) and Xvfb, log a pick place, and then:
#
# - pick: ui_click_pick of the logged place clicks there and the script goes on;
# - missed-pick, missed-sketch, missed-view: ui_click_pick of a place not
#   logged, ui_sketch_click without the sketch view's placement, ui_view_click
#   without the view's area: the script ends with status 1 at that step, its
#   FAIL line names what was missing, and xdotool is not called;
# - missed-inline: a test's own `xdotool mousemove $(ui_pick_at …) click 1`
#   ends the same way (the library's ui_fail ends the test's shell from the
#   subshell), never going on;
# - missed-own-fail: the same with a test's own ui_fail (one that shows
#   several instances' logs, built on ui_fail_begin and ui_fail_end).
# - captured (mitcad#5742): the same failure while the app is up (a stand-in
#   process) leaves a picture of the screen beside the kept logs,
#   fail-child.fail-<line>.png with the test script's line of the failing
#   call, its place printed; the stand-in for xwd dumps noise that PNG
#   cannot compress, so the picture is made smaller to stay within 300 kB;
# - captured-own-fail: a test's own ui_fail takes one the same way;
# - driver-captured: none when the app's test driver logged its own failed
#   step (it takes its own picture), and none in the cases above, whose app
#   is not up.
# - none-logged, none-pattern (mitcad#6474): ui_expect_none under pipefail
#   finds the unwanted line with over a megabyte of log after it, where
#   `tail … | grep -q … && ui_fail` passed (the writer died of SIGPIPE);
# - none-before: a line logged before the mark does not count.
# - and the library defines no function twice (the later one would replace
#   the first for every test).
#
# Usage: tools/check-ui-test-fail.sh [DIR]
#   its scratch files in DIR, overwritten by each run (default
#   build/ui-test-fail-self-test). The runs keep their failed logs in DIR's
#   kept/ (MITCAD_UI_LOG_DIR), so that none is left in /tmp.
set -u

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
WORK=${1:-$ROOT/build/ui-test-fail-self-test}
mkdir -p "$WORK/bin" "$WORK/kept" || exit 2
WORK=$(cd "$WORK" && pwd)
failures=0

# Stand-ins: Xvfb is only looked for; xdotool notes each call's arguments.
printf '#!/bin/sh\nexit 0\n' > "$WORK/bin/Xvfb"
printf '#!/bin/sh\nprintf "%%s\\n" "$*" >> "$WORK/xdotool.args"\n' > "$WORK/bin/xdotool"
chmod +x "$WORK/bin/Xvfb" "$WORK/bin/xdotool"
# xwd -root: a 400 x 300 dump of noise in the usual layout (32-bit pixels,
# B G R X), about 360 kB as PNG at full size.
cat > "$WORK/bin/xwd" << 'EOF'
#!/usr/bin/env python3
import os
import struct
import sys
w, h = 400, 300
header = struct.pack(">25I", 100, 7, 2, 24, w, h, 0, 0, 32, 0, 32, 32, w * 4, 4,
                     0xFF0000, 0xFF00, 0xFF, 8, 256, 0, w, h, 0, 0, 0)
sys.stdout.buffer.write(header + os.urandom(w * h * 4))
EOF
chmod +x "$WORK/bin/xwd"

# The test script: sources the library, logs one pick place, runs CASE's
# step and then says it went on.
cat > "$WORK/fail-child-test.sh" << 'EOF'
#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
source "$UI_TEST_LIB"
# The window's place on the screen (ui_start_app sets it).
X=100
Y=50
printf '%s\n' "Pick places:" "Pick face F2.b0/F2:top at 10,20" > "$UI_LOG"
# The app up (a stand-in process), or its test driver's failure logged.
case $CASE in
  captured*) sleep 30 & UI_RUNNER=$! ;;
  driver-captured)
    sleep 30 & UI_RUNNER=$!
    echo "TestDriver: FAIL line 3: a step failed" >> "$UI_LOG"
    ;;
esac
case $CASE in
  pick) ui_click_pick "face F2.b0/F2:top" ;;
  missed-pick) ui_click_pick "face F2.b0/F2:end" ;;
  missed-sketch) ui_sketch_click 10 20 ;;
  missed-view) ui_view_click 50 50 ;;
  missed-inline) xdotool mousemove $(ui_pick_at "face F2.b0/F2:end") click 1 ;;
  missed-own-fail)
    ui_fail() {
      ui_fail_begin
      echo "FAIL: $1"
      echo "--- the logs of every instance"
      ui_fail_end
    }
    xdotool mousemove $(ui_pick_at "face F2.b0/F2:end") click 1
    ;;
  captured) ui_click_pick "face F2.b0/F2:end" ;;
  captured-own-fail)
    ui_fail() {
      ui_fail_begin
      echo "FAIL: $1"
      ui_fail_end
    }
    ui_fail "a step of the test's own"
    ;;
  driver-captured) ui_click_pick "face F2.b0/F2:end" ;;
  none-*)
    set -uo pipefail
    [ "$CASE" != none-before ] || echo "Body F2.b0 cut…" >> "$UI_LOG"
    ui_mark
    [ "$CASE" = none-before ] || echo "Body F2.b0 cut…" >> "$UI_LOG"
    seq -f "log line %.0f" 1 100000 >> "$UI_LOG"
    if [ "$CASE" = none-pattern ]; then
      ui_expect_none -E "^Body F[0-9]+\.b0 cut" "no body is cut"
    else
      ui_expect_none "F2.b0 cut…" "the body is not cut"
    fi
    ;;
esac
echo "went on after the step"
exit 0
EOF

fail() {
  echo "FAIL: $1"
  failures=$((failures + 1))
}

# run CASE: the script's output in $WORK/out, its status in $status, the
# xdotool calls in $WORK/xdotool.args. A core tag of its own, so the library
# reads no crash backtraces for these failures (none crashes).
status=0
run() {
  : > "$WORK/xdotool.args"
  env PATH="$WORK/bin:$PATH" CASE="$1" WORK="$WORK" UI_TEST_LIB="$ROOT/tools/ui-test-lib.sh" \
    MITCAD_UI_LOG_DIR="$WORK/kept" MITCAD_TEST_CORE_TAG=ui-test-fail-self-test DISPLAY= \
    bash "$WORK/fail-child-test.sh" > "$WORK/out" 2>&1
  status=$?
}

# expect_failed CASE "FAIL line" [xdotool]: the case ended at its step with
# the FAIL line; without "xdotool", xdotool was not called either.
expect_failed() {
  [ "$status" = 1 ] || fail "$1: status $status, not 1"
  grep -qxF -- "FAIL: $2" "$WORK/out" || fail "$1: no 'FAIL: $2' line"
  ! grep -qF "went on after the step" "$WORK/out" || fail "$1: the test went on after the failed step"
  if [ "${3:-}" != xdotool ] && [ -s "$WORK/xdotool.args" ]; then
    fail "$1: xdotool was called ($(tr '\n' '|' < "$WORK/xdotool.args"))"
  fi
  ! grep -qF "FAIL" "$WORK/xdotool.args" || fail "$1: the FAIL line went to xdotool"
}

run pick
[ "$status" = 0 ] || fail "pick: status $status, not 0"
[ "$(cat "$WORK/xdotool.args")" = "mousemove 110 70 click 1" ] ||
  fail "pick: xdotool called with '$(tr '\n' '|' < "$WORK/xdotool.args")', not 'mousemove 110 70 click 1'"
grep -qF "went on after the step" "$WORK/out" || fail "pick: the test did not go on after the pick"

run missed-pick
expect_failed missed-pick "no pick place logged for 'face F2.b0/F2:end'"
run missed-sketch
expect_failed missed-sketch "the app did not log the sketch view"
run missed-view
expect_failed missed-view "the app did not log its view area"
# A test's own substitution: the test's shell ends when the subshell
# signals it, before its next command (bash runs the trap then); xdotool may
# have been called with the empty place, never with the FAIL line.
run missed-inline
expect_failed missed-inline "no pick place logged for 'face F2.b0/F2:end'" xdotool
run missed-own-fail
expect_failed missed-own-fail "no pick place logged for 'face F2.b0/F2:end'" xdotool
! grep -qF "the screen at the failure" "$WORK/out" || fail "missed-own-fail: a picture without the app up"

# expect_picture CASE "call": the case's picture of the screen, named by the
# test script's line of the call, written now, a PNG of at most 300 kB made
# smaller than the 400 pixels wide screen.
expect_picture() {
  local line picture bytes width
  line=$(grep -nF -- "$2" "$WORK/fail-child-test.sh" | head -1 | cut -d: -f1)
  picture=$WORK/kept/fail-child.fail-$line.png
  grep -qxF -- "the screen at the failure: $picture" "$WORK/out" ||
    { fail "$1: no 'the screen at the failure: $picture' line"; return; }
  [ "$picture" -nt "$WORK/capture.mark" ] || { fail "$1: $picture is not this run's"; return; }
  [ "$(head -c 8 "$picture" | od -An -tx1 | tr -d ' \n')" = 89504e470d0a1a0a ] || fail "$1: $picture is no PNG"
  bytes=$(wc -c < "$picture")
  [ "$bytes" -le 300000 ] || fail "$1: $picture has $bytes bytes, more than 300000"
  width=$(od -An -tu1 -j16 -N4 "$picture" | awk '{ for (i = 1; i <= NF; i++) width = width * 256 + $i } END { print width + 0 }')
  [ "${width:-0}" -gt 0 ] && [ "$width" -lt 400 ] || fail "$1: $picture is $width pixels wide, not made smaller"
}

: > "$WORK/capture.mark"
sleep 1
run captured
expect_failed captured "no pick place logged for 'face F2.b0/F2:end'"
expect_picture captured '  captured) ui_click_pick'
run captured-own-fail
expect_failed captured-own-fail "a step of the test's own"
expect_picture captured-own-fail "ui_fail \"a step of the test's own\""
run driver-captured
expect_failed driver-captured "no pick place logged for 'face F2.b0/F2:end'"
! grep -qF "the screen at the failure" "$WORK/out" ||
  fail "driver-captured: a picture although the app's test driver took its own"

# "Not logged" with much of the log after the line (mitcad#6474).
run none-logged
expect_failed none-logged "the body is not cut: logged since the mark: Body F2.b0 cut..."
run none-pattern
expect_failed none-pattern "no body is cut: logged since the mark: Body F2.b0 cut..."
run none-before
[ "$status" = 0 ] || fail "none-before: status $status, not 0"
grep -qxF "ok   the body is not cut" "$WORK/out" || fail "none-before: a line before the mark counted"

# The library defines each function once: a second definition later in the
# file replaces the first one for every test (mitcad#5742's picture helper,
# first named ui_capture, was replaced so by the existing ui_capture file.png).
twice=$(sed -n 's/^\([a-z_][a-z0-9_]*\)() {.*/\1/p' "$ROOT/tools/ui-test-lib.sh" | sort | uniq -d | tr '\n' ' ')
[ -z "$twice" ] || fail "the library defines functions more than once: $twice"

if [ "$failures" != 0 ]; then
  echo "$failures check(s) failed; the last case's output:"
  cat "$WORK/out"
  exit 1
fi
echo "ok   a UI test library helper's failure inside a command substitution ends the test at its step"
echo "ok   a failure while the app is up leaves a picture of the screen beside the kept logs"
echo "ok   ui_expect_none finds an unwanted line however much of the log follows it"
