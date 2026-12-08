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
#   <name>.<instance>.app.log) and gone from /tmp.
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
  pass | pass-instances) exit 0 ;;
  pass-own-trap) trap 'false; ui_cleanup' EXIT; exit 0 ;;
  fail | fail-instances) exit 1 ;;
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

if [ "$failures" != 0 ]; then
  echo "$failures check(s) failed; the last case's output:"
  cat "$WORK/out"
  exit 1
fi
echo "ok   the UI test library leaves no log of a passed test in /tmp and keeps a failed test's"
