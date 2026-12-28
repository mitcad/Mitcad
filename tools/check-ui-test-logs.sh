#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# What the Linux UI test library leaves of the application's logs in /tmp
# when a test ends (mitcad#3612; the ctest repo.ui-test-logs). The library
# (tools/ui-test-lib.sh) writes each test's application log to
# /tmp/mitcad-ui.log.*; on the test nodes /tmp is in memory, and the logs of
# passed tests filled it. Checked without the app: small scripts source the
# library with stand-ins for xdotool and Xvfb and end in different ways:
#
# - passed (exit 0): no log left, also when the test's own EXIT trap runs a
#   failing command before ui_cleanup, and for every instance (ui_instance);
# - failed (exit 1, a status that the test's own trap runs a passing
#   command after, a TERM signal): the log kept in /tmp with its path
#   printed, or with MITCAD_UI_LOG_DIR copied there (each instance's as
#   <name>.<instance>.app.log) and gone from /tmp;
# - a crash report in the test's data folder (mitcad#4881): a failed test's
#   copied into MITCAD_UI_LOG_DIR as <name>.crash, or its stack printed
#   without that folder; a passed test's not kept;
# - slow steps (mitcad#5740): the driver's, the library's own and the
#   application's exit after the driver's end printed once each at the
#   test's end ("slow step …"), `wait "$UI_RUNNER"` keeping the process's
#   status, and the steps' file gone with the test's settings folder; the
#   test's own time after the application's end is one too (mitcad#7439).
#
# Usage: tools/check-ui-test-logs.sh [DIR]
#   its scratch files in DIR, overwritten by each run (default
#   build/ui-test-logs-self-test). The logs a case keeps in /tmp are removed
#   after the case.
set -u

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
WORK=${1:-$ROOT/build/ui-test-logs-self-test}
mkdir -p "$WORK/bin" "$WORK/kept" || exit 2
WORK=$(cd "$WORK" && pwd)
failures=0

# Stand-ins: the library only checks that these are there.
for tool in xdotool Xvfb; do
  printf '#!/bin/sh\nexit 0\n' > "$WORK/bin/$tool"
  chmod +x "$WORK/bin/$tool"
done

# The test script: sources the library, writes a line into each log and
# their paths into $WORK/paths, then ends as CASE says.
cat > "$WORK/logs-child-test.sh" << 'EOF'
#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
source "$UI_TEST_LIB"
case $CASE in
  *-instances)
    ui_instance a
    echo "log a" > "$UI_LOG"
    ui_instance b
    echo "log b" > "$UI_LOG"
    printf '%s\n' "$UI_INSTANCE_a_LOG" "$UI_LOG" > "$WORK/paths"
    ;;
  *)
    echo "log" > "$UI_LOG"
    printf '%s\n' "$UI_LOG" > "$WORK/paths"
    ;;
esac
case $CASE in
  *-crash)
    # A crash report where the app's crash handler writes it: the test's
    # own data folder, which ui_cleanup removes.
    mkdir -p "$XDG_DATA_HOME/MitCad/MitCad/crashes"
    printf 'signal: SIGSEGV\nstack:\nframe one\nactions:\nend\n' \
      > "$XDG_DATA_HOME/MitCad/MitCad/crashes/crash-1-2.crash"
    ;;
esac
case $CASE in
  *-slow)
    # mitcad#5740: a driver's step, the library's own time from 2 s ago,
    # and an application whose driver ended it 3 s ago, waited for.
    printf 'TestDriver\ta.mitcad-ui:24\t70.2\tclick-pick face\n' >> "$MITCAD_TEST_SLOW_LOG"
    ui_now_ms
    ui_slow_note $((UI_NOW_MS - 2000)) "the test's own"
    (exit 7) &
    UI_RUNNER=$!
    UI_LEFT=$UI_CONFIG/ui-left.test
    echo $((UI_NOW_MS - 3000)) > "$UI_LEFT"
    wait "$UI_RUNNER"
    echo "wait status $?"
    UI_RUNNER=""
    # mitcad#7439: that application ended 4 s ago, and the test's checks
    # since then are no step.
    UI_ALONE_MS=$((UI_ALONE_MS - 4000))
    echo "$MITCAD_TEST_SLOW_LOG" >> "$WORK/paths"
    ;;
esac
case $CASE in
  pass | pass-instances | pass-crash | pass-slow) exit 0 ;;
  pass-own-trap) trap 'false; ui_cleanup' EXIT; exit 0 ;;
  fail | fail-instances | fail-crash) exit 1 ;;
  fail-own-trap) trap 'true; ui_cleanup' EXIT; exit 3 ;;
  fail-term) kill -TERM $$; sleep 5; exit 0 ;;
esac
EOF

fail() {
  echo "FAIL: $1"
  failures=$((failures + 1))
}

# run CASE [log dir]: the script's output in $WORK/out.
run() {
  : > "$WORK/paths"
  env PATH="$WORK/bin:$PATH" CASE="$1" WORK="$WORK" UI_TEST_LIB="$ROOT/tools/ui-test-lib.sh" \
    MITCAD_UI_LOG_DIR="${2:-}" DISPLAY= \
    bash "$WORK/logs-child-test.sh" > "$WORK/out" 2>&1
}

# expect_gone CASE: none of the case's logs is left in /tmp.
expect_gone() {
  local path
  [ -s "$WORK/paths" ] || { fail "$1: the script wrote no log paths"; return; }
  while IFS= read -r path; do
    if [ -e "$path" ]; then
      fail "$1: $path is left after a passed test"
      rm -f "$path"
    fi
  done < "$WORK/paths"
}

# expect_kept CASE: each of the case's logs is still in /tmp, its path
# printed; removed afterwards.
expect_kept() {
  local path
  [ -s "$WORK/paths" ] || { fail "$1: the script wrote no log paths"; return; }
  while IFS= read -r path; do
    [ -f "$path" ] || fail "$1: $path is gone after a failed test"
    grep -qxF "the application's log: $path" "$WORK/out" || fail "$1: the kept log's path is not printed"
    rm -f "$path"
  done < "$WORK/paths"
}

for case in pass pass-own-trap pass-instances; do
  run "$case"
  expect_gone "$case"
  run "$case" "$WORK/kept"
  expect_gone "$case (with a log folder)"
done
for case in fail fail-own-trap fail-term fail-instances; do
  run "$case"
  expect_kept "$case"
done

# With a log folder, a failed test's logs are copied there and gone from
# /tmp.
for case in fail fail-instances; do
  rm -f "$WORK"/kept/*.app.log
  run "$case" "$WORK/kept"
  expect_gone "$case (with a log folder)"
  if [ "$case" = fail ]; then
    grep -qxF log "$WORK/kept/logs-child.app.log" 2> /dev/null || fail "$case: the log is not in the log folder"
    grep -qxF "the application's log: $WORK/kept/logs-child.app.log" "$WORK/out" ||
      fail "$case: the copy's path is not printed"
  else
    grep -qxF "log a" "$WORK/kept/logs-child.a.app.log" 2> /dev/null || fail "$case: instance a's log is not in the log folder"
    grep -qxF "log b" "$WORK/kept/logs-child.b.app.log" 2> /dev/null || fail "$case: instance b's log is not in the log folder"
  fi
done

# A failed test's crash reports (mitcad#4881): with a log folder copied
# there as <name>.crash, its place printed; without one their stack printed,
# as the data folder is removed. A passed test's are not kept.
rm -f "$WORK/kept/logs-child.crash"
run pass-crash "$WORK/kept"
expect_gone "pass-crash (with a log folder)"
[ ! -e "$WORK/kept/logs-child.crash" ] || fail "pass-crash: a passed test's crash report is kept"
run fail-crash "$WORK/kept"
expect_gone "fail-crash (with a log folder)"
grep -qxF "frame one" "$WORK/kept/logs-child.crash" 2> /dev/null ||
  fail "fail-crash: the crash report is not in the log folder"
grep -qxF "the crash report: $WORK/kept/logs-child.crash" "$WORK/out" ||
  fail "fail-crash: the kept crash report's place is not printed"
run fail-crash
expect_kept "fail-crash"
grep -qxF "frame one" "$WORK/out" || fail "fail-crash: without a log folder the crash's stack is not printed"

# The slow steps (mitcad#5740): each printed once at the test's end, the
# library's own with the test script's line, wait's status the process's,
# and their file gone with the settings folder.
run pass-slow
expect_gone pass-slow
[ "$(grep -cxF 'slow step a.mitcad-ui:24 (70.2 s, TestDriver): click-pick face' "$WORK/out")" = 1 ] ||
  fail "pass-slow: the driver's slow step is not printed once"
grep -qE "^slow step logs-child-test\.sh:[0-9]+ \(2\.[0-9] s, ui-test-lib\): the test's own$" "$WORK/out" ||
  fail "pass-slow: the library's own slow step is not printed"
grep -qE "^slow step logs-child-test\.sh:[0-9]+ \(3\.[0-9] s, ui-test-lib\): the application's exit after the driver's end$" \
  "$WORK/out" || fail "pass-slow: the application's exit is not printed"
[ "$(grep -cE "^slow step [^ ]+ \([45]\.[0-9] s, ui-test-lib\): the test's own work up to its end, no application running$" "$WORK/out")" = 1 ] ||
  fail "pass-slow: the test's own time after the application's end is not printed once"
grep -qxF "wait status 7" "$WORK/out" || fail "pass-slow: wait's status is not the process's"

if [ "$failures" != 0 ]; then
  echo "$failures check(s) failed; the last case's output:"
  cat "$WORK/out"
  exit 1
fi
echo "ok   the UI test library leaves no log of a passed test in /tmp and keeps a failed test's, and its crash reports"
