#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The numbers the tests measured in the check log (the ctest
# repo.check-measured-lines, mitcad#6366): measured_lines, cut out of
# tools/check-all.sh itself, on made logs. Checked:
#
# - a passed test's "measured: " line is printed with the test's name, with
#   and without the "-- " of CMake's message(STATUS), each line of a test;
# - a log older than the step (an earlier check's) and a line that only
#   mentions the word give nothing;
# - a line never looks like a failed test's to the check log's readers;
# - a folder without logs gives nothing and is no failure;
# - the check script calls it for each step's logs.
#
# Usage: tools/check-measured-lines.sh [DIR]
#   its scratch files in DIR, overwritten by each run (default
#   build/check-measured-lines-self-test).
set -uo pipefail

ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
CHECK=$ROOT/tools/check-all.sh
WORK=${1:-$ROOT/build/check-measured-lines-self-test}
mkdir -p "$WORK/logs" "$WORK/empty" || exit 2
failures=0
fail() {
  echo "FAIL: $*" >&2
  failures=$((failures + 1))
}

source "$ROOT/tools/corpus-part-headers.sh"
text=$(awk '$0 == "measured_lines() {" { on = 1 } on { print } on && $0 == "}" { exit }' "$CHECK")
[ -n "$text" ] || fail "check-all.sh has no function measured_lines"
eval "$text"

printf '%s\n' '7: Test command: /usr/bin/cmake -P a.cmake' \
  '7: -- measured: the answer for 4200 rows 352 ms' '7: -- the time was measured: yes' \
  '1/1 Test #7: cli.a ....   Passed    0.10 sec' > "$WORK/logs/cli.a.log"
printf '%s\n' '12: measured: one 1 ms' '12: measured: two - 2 ms, none FAILED' > "$WORK/logs/geometry.b.log"
printf '%s\n' '3: -- measured: an earlier check 9 ms' > "$WORK/logs/cli.old.log"
printf '%s\n' '4: nothing to tell' > "$WORK/logs/cli.quiet.log"
: > "$WORK/started"
# Fixed times, not the order of writing within a second.
touch -d 2026-01-01T12:00:00 "$WORK/started"
touch -d 2026-01-01T12:30:00 "$WORK/logs/cli.a.log" "$WORK/logs/geometry.b.log" "$WORK/logs/cli.quiet.log"
touch -d 2025-12-31T12:00:00 "$WORK/logs/cli.old.log"

want='   cli.a: measured: the answer for 4200 rows 352 ms
   geometry.b: measured: one 1 ms
   geometry.b: measured: two -- 2 ms, none failed'
got=$(measured_lines "$WORK/logs" "$WORK/started") || fail "measured_lines failed"
[ "$got" = "$want" ] || fail "the lines (expected, then got):"$'\n'"$want"$'\n'"----"$'\n'"$got"
got=$(measured_lines "$WORK/empty" "$WORK/started") || fail "a folder without logs is a failure"
[ -z "$got" ] || fail "a folder without logs: $got"

grep -qxF '      measured_lines "$out/logs" "$out/changed.txt"' "$CHECK" ||
  fail "check-all.sh does not print the measured lines of a step"

[ "$failures" = 0 ] || exit 1
echo "check-measured-lines: passed"
