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
esac
echo "went on after the step"
exit 0
EOF

fail() {
  echo "FAIL: $1"
  failures=$((failures + 1))
}

# run CASE: the script's output in $WORK/out, its status in $status, the
# xdotool calls in $WORK/xdotool.args.
status=0
run() {
  : > "$WORK/xdotool.args"
  env PATH="$WORK/bin:$PATH" CASE="$1" WORK="$WORK" UI_TEST_LIB="$ROOT/tools/ui-test-lib.sh" \
    MITCAD_UI_LOG_DIR="$WORK/kept" DISPLAY= \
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

if [ "$failures" != 0 ]; then
  echo "$failures check(s) failed; the last case's output:"
  cat "$WORK/out"
  exit 1
fi
echo "ok   a UI test library helper's failure inside a command substitution ends the test at its step"
