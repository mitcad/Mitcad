#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The macOS UI test library's picture of the screen at a test's own failure
# (mitcad#5743; the ctest repo.macos-ui-fail-picture), checked without the
# app: a small script sources tools/ui-macos-lib.sh with a stand-in for the
# running app (a process that sleeps) and one for screencapture on its PATH,
# and fails a check. In every case the FAIL line comes, the script goes on
# and the failures are counted, and:
#
# - screen: screen.fail-<line>.png in the output folder, <line> the script's
#   line of the failing call, its place printed; a second failure of the same
#   run takes none;
# - big: a picture over 300 kB (noise, which PNG cannot compress) is made
#   smaller to fit (with the system's own sips);
# - driver: the app's test driver (a stand-in that answers the request file)
#   gives the picture, and the screen is not read;
# - driver-silent: a driver that does not answer is left after its time, and
#   the screen is read;
# - overtime: ui_run_app takes the picture of an app over its time before it
#   stops it;
# - deadline: ui_run_app ends an app within its time but at ctest's limit
#   of the test (MITCAD_TEST_TIMEOUT), and says so;
# - refused, failing, empty, hanging: no permission to record the screen, a
#   screencapture that fails, writes nothing or does not end: one line says
#   why there is no picture, and no screencapture runs without the
#   permission;
# - driver-failed, ended, unset: nothing is taken or said when the driver
#   logged its own failed step, the app has ended, or
#   MITCAD_TEST_FAILURE_PICTURE is empty.
#
# Usage: tools/check-ui-macos-fail.sh [DIR]
#   its scratch files in DIR, a folder per case, overwritten by each run
#   (default build/ui-macos-fail-self-test).
set -u

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
WORK=${1:-$ROOT/build/ui-macos-fail-self-test}
mkdir -p "$WORK/bin" || exit 2
WORK=$(cd "$WORK" && pwd)
failures=0

# Two pictures: a small one, and noise of about 1.4 MB.
python3 -I - "$WORK/small.png" "$WORK/big.png" << 'EOF_PY' || exit 2
import os
import struct
import sys
import zlib


def png(path, width, height, row):
    def chunk(kind, data):
        return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))
    rows = b"".join(b"\0" + row(width * 3) for _ in range(height))
    with open(path, "wb") as out:
        out.write(b"\x89PNG\r\n\x1a\n" + chunk(b"IHDR", struct.pack(">IIBBBBB", width, height, 8, 2, 0, 0, 0)) +
                  chunk(b"IDAT", zlib.compress(rows)) + chunk(b"IEND", b""))


png(sys.argv[1], 64, 40, bytes)
png(sys.argv[2], 800, 600, os.urandom)
EOF_PY

# The stand-in for screencapture: its last argument is the file.
cat > "$WORK/bin/screencapture" << 'EOF_TOOL'
#!/usr/bin/env bash
echo "$*" >> "$CASE_DIR/screencapture.args"
for file; do :; done
case $CASE in
  big) cp "$WORK/big.png" "$file" ;;
  failing) echo "could not create image from display" >&2; exit 1 ;;
  empty) : > "$file" ;;
  hanging) exec sleep 60 ;;
  *) cp "$WORK/small.png" "$file" ;;
esac
EOF_TOOL
# The stand-in for the app in ui_run_app.
printf '#!/bin/sh\nexec sleep 60\n' > "$WORK/bin/app"
chmod +x "$WORK/bin/screencapture" "$WORK/bin/app"

# The test script. The failing calls are the lines marked "the failing call".
cat > "$WORK/fail-child-test.sh" << 'EOF_CHILD'
#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
source "$UI_TEST_LIB"
# What ui_init and ui_run_app set, without the app and the GUI lock.
UI_OUT=$CASE_DIR
UI_ROOT=$CASE_DIR/root
UI_LOG_FILE=$UI_OUT/app.log
UI_GUI_LOCK_HELD=1
UI_APP=$WORK/bin/app
UI_TIMEOUT=1
MITCAD_TEST_FAILURE_PICTURE=$UI_OUT/screen
trap ui_stop_app EXIT
ui_screen_readable() { [ "$CASE" != refused ]; }
case $CASE in
  driver)
    echo "TestDriver: line 1: wait-log 'x'" >> "$UI_LOG_FILE"
    (
      while [ ! -f "$UI_OUT/screen.request" ]; do sleep 0.1; done
      line=$(cat "$UI_OUT/screen.request")
      rm -f "$UI_OUT/screen.request"
      cp "$WORK/small.png" "$UI_OUT/screen.fail-$line.png"
      echo "TestDriver: the screen at the failure (the app's windows, 64 x 40, 1 kB): $UI_OUT/screen.fail-$line.png" \
        >> "$UI_LOG_FILE"
      exec sleep 60
    ) &
    UI_PID=$!
    ;;
  driver-silent) echo "TestDriver: line 1: wait-log 'x'" >> "$UI_LOG_FILE" ;;
  driver-failed) echo "TestDriver: FAIL line 3: a step failed" >> "$UI_LOG_FILE" ;;
  unset) MITCAD_TEST_FAILURE_PICTURE= ;;
  deadline) UI_TIMEOUT=60 MITCAD_TEST_TIMEOUT=31 ;;
esac
case $CASE in
  driver | ended | overtime | deadline) ;;
  *) sleep 60 & UI_PID=$! ;;
esac
if [ "$CASE" = overtime ] || [ "$CASE" = deadline ]; then
  ui_run_app "$CASE" # the failing call
else
  ui_fail "a check of the test" # the failing call
  ui_fail "a second check"
fi
echo "went on with $UI_FAILURES failures"
EOF_CHILD

fail() {
  echo "FAIL: $1"
  failures=$((failures + 1))
}

# run CASE failures: the case in its own folder $dir, the script's output in
# $dir/output; it went on and counted that many failures. $picture is where
# its picture belongs.
run() {
  local call=ui_fail
  case $1 in overtime | deadline) call=ui_run_app ;; esac
  dir=$WORK/case-$1
  mkdir -p "$dir/root" || exit 2
  # An earlier run's picture must not stand in for this one's.
  find "$dir" -type f -name '*.png' -delete
  : > "$dir/app.log"
  : > "$dir/screencapture.args"
  picture=$dir/screen.fail-$(grep -n "^  $call .*# the failing call" "$WORK/fail-child-test.sh" | cut -d: -f1).png
  env -u MITCAD_TEST_TIMEOUT PATH="$WORK/bin:$PATH" CASE="$1" CASE_DIR="$dir" WORK="$WORK" \
    UI_TEST_LIB="$ROOT/tools/ui-macos-lib.sh" \
    UI_PICTURE_SECONDS="${SECONDS_LIMIT:-10}" MITCAD_TEST_HEADLESS=0 MITCAD_UI_LLDB=0 \
    bash "$WORK/fail-child-test.sh" > "$dir/output" 2>&1
  grep -q '^FAIL: ' "$dir/output" || fail "$1: no FAIL line"
  grep -qxF "went on with $2 failures" "$dir/output" || fail "$1: did not go on with $2 failures"
  if [ -e "$dir/screen.request" ]; then fail "$1: the request file is left"; fi
}

# taken CASE calls: one picture, at its place, of at most 300 kB, named
# once; screencapture was called that many times.
taken() {
  local size
  if [ -s "$picture" ]; then
    size=$(($(wc -c < "$picture")))
    [ "$size" -le 300000 ] || fail "$1: the picture has $size bytes"
    [ "$(head -c 4 "$picture" | od -An -tx1 | tr -d ' \n')" = 89504e47 ] || fail "$1: $picture is not a PNG"
  else
    fail "$1: no $picture"
  fi
  [ "$(find "$dir" -name 'screen.*.png' | wc -l)" -eq 1 ] || fail "$1: not one picture"
  [ "$(grep -cxF -- "the screen at the failure: $picture" "$dir/output")" = 1 ] ||
    fail "$1: not one line 'the screen at the failure: $picture'"
  calls "$1" "$2"
}

# calls CASE number: how often the screen was read.
calls() {
  [ "$(wc -l < "$dir/screencapture.args")" -eq "$2" ] || fail "$1: the screen was not read $2 times"
}

# none CASE calls [why]: no picture; one line says why, or without a reason
# nothing is said.
none() {
  [ -z "$(find "$dir" -name 'screen.*.png')" ] || fail "$1: a picture"
  if [ -n "${3:-}" ]; then
    [ "$(grep -cxF -- "note: no picture of the screen at the failure ($3)" "$dir/output")" = 1 ] ||
      fail "$1: not one note '$3'"
  elif grep -q 'the screen at the failure' "$dir/output"; then
    fail "$1: a line about a picture"
  fi
  calls "$1" "$2"
}

# ended CASE: the case's result, with its output when one of its checks
# failed.
seen=0
ended() {
  if [ "$failures" -gt "$seen" ]; then
    sed "s/^/     $1 | /" "$dir/output"
    seen=$failures
  else
    echo "ok   $1"
  fi
}

run screen 2; taken screen 1; ended screen
run big 2; taken big 1; ended big
run driver 2; taken driver 0; ended driver
SECONDS_LIMIT=2 run driver-silent 2; taken driver-silent 1; ended driver-silent
run overtime 1; taken overtime 1; ended overtime
run deadline 1; taken deadline 1
grep -Eq '^FAIL: deadline: .* within [0-9]+ s, stopped before ctest.s limit of 31 s$' "$dir/output" ||
  fail "deadline: ctest's limit is not named"
ended deadline
run refused 2; none refused 0 "this session may not record the screen"; ended refused
run failing 2; none failing 1 "screencapture gave no picture"; ended failing
run empty 2; none empty 1 "screencapture gave no picture"; ended empty
SECONDS_LIMIT=1 run hanging 2; none hanging 1 "screencapture did not end in 1 s"; ended hanging
run driver-failed 2; none driver-failed 0; ended driver-failed
run ended 2; none ended 0; ended ended
run unset 2; none unset 0; ended unset

if [ "$failures" -gt 0 ]; then
  echo "FAIL: $failures check(s) of the macOS UI test library's failure picture"
  exit 1
fi
echo "PASS: the macOS UI test library's picture of the screen at a failure"
