#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/TestDriver.cpp tools/ui-scripts/failure-picture.mitcad-ui
# A picture of the screen at a UI test's failure (mitcad#5742), with the real
# app on the test's Xvfb display:
#   - the app's test driver, at a step that fails on purpose
#     (tools/ui-scripts/failure-picture.mitcad-ui, line 5), saves
#     <MITCAD_TEST_FAILURE_PICTURE>.fail-5.png before it leaves and logs its
#     place after its FAIL line: a PNG of the screen with the window on it,
#     of at most 300 kB;
#   - the test library's ui_failure_picture (what ui_fail takes while the
#     app is up) saves <prefix>.fail-<the test script's line>.png from the display.
# Both go into the test's own folder, so this passing test leaves no picture
# beside the check's logs. (tools/check-ui-test-fail.sh, the ctest
# repo.ui-test-fail, checks the library's side without the app: ui_fail's
# picture, its line in the name, the size limit, and none when the app has
# ended or its driver took one.)
# Usage: tools/ui-failure-picture-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
work=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-failure-picture.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

# expect_png path what: a PNG of at most 300 kB with something on it (a
# picture of one colour is a few kB).
expect_png() {
  local bytes
  [ -s "$1" ] || ui_fail "$2: no picture $1"
  [ "$(head -c 8 "$1" | od -An -tx1 | tr -d ' \n')" = 89504e470d0a1a0a ] || ui_fail "$2: $1 is no PNG"
  bytes=$(wc -c < "$1")
  [ "$bytes" -le 300000 ] || ui_fail "$2: $1 has $bytes bytes, more than 300000"
  [ "$bytes" -ge 20000 ] || ui_fail "$2: $1 has only $bytes bytes: nothing of the screen in it?"
  echo "ok   $2 ($bytes bytes)"
}

ui_start_display

# The test driver's picture at its failed step, into this test's folder; the
# library's own place (beside the check's logs) again for this test's own
# failures once that app has ended.
kept_picture=${MITCAD_TEST_FAILURE_PICTURE:-}
export MITCAD_TEST_FAILURE_PICTURE=$work/driver
export MITCAD_TEST_INPUT=$here/ui-scripts/failure-picture.mitcad-ui
ui_start_app --ui=qt --no-mcp
if [ -n "$kept_picture" ]; then
  export MITCAD_TEST_FAILURE_PICTURE=$kept_picture
else
  unset MITCAD_TEST_FAILURE_PICTURE
fi
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the script's failing step did not end the app in 60 s"
wait "$UI_RUNNER"
status=$?
UI_RUNNER=""
[ "$status" = 1 ] || ui_fail "the app ended with status $status, not 1 of a failed step"
grep -q '^TestDriver: FAIL line 5: ' "$UI_LOG" || ui_fail "no FAIL line of the script's line 5"
grep -qE "^TestDriver: the screen at the failure \\(the screen, [0-9]+ x [0-9]+, [0-9]+ kB\\): $work/driver\\.fail-5\\.png$" \
  "$UI_LOG" || ui_fail "the driver did not log the picture's place"
expect_png "$work/driver.fail-5.png" "the test driver's picture of the screen at its failed step"

# The library's picture while the app is up (ui_fail's ui_failure_picture).
unset MITCAD_TEST_INPUT
ui_start_app --ui=qt --no-mcp
(
  MITCAD_TEST_FAILURE_PICTURE=$work/shell
  ui_failure_picture
) > "$work/capture.out" 2>&1
picture=$(sed -n 's/^the screen at the failure: //p' "$work/capture.out")
case $picture in
  "$work"/shell.fail-[0-9]*.png) ;;
  *) ui_fail "ui_failure_picture named no picture of the test's line: $(cat "$work/capture.out")" ;;
esac
[ "$picture" != "$work/shell.fail-0.png" ] || ui_fail "ui_failure_picture did not find the test script's line"
expect_png "$picture" "ui_fail's picture of the screen while the app is up"

ui_finish 'UI failure pictures'
