#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/WorkTime.hpp app/files/MainWindowWorkTime.cpp app/files/DesignActivity.cpp
# check-all sources: app/files/DesignActivity.hpp app/files/MainWindowLocks.cpp app/WindowManager.cpp app/MainWindow.cpp
# check-all sources: app/browser/DesignPropertiesDialog.cpp app/view/ViewController.cpp app/framework/AppSettings.cpp
# check-all sources: app/view/PreferencePages.cpp
# check-all sources: core/model/src/file/statistics.rs core/model-api/src/design_properties.rs core/ffi/src/lib.rs tools/cli
# check-all sources: tools/ui-scripts/work-time.mitcad-ui tools/ui-scripts/open-designs-list.json
# How long a design has been open and worked on (mitcad#6378, GitHub
# mitcad/Mitcad#1894) through the real UI: Idle after in Preferences, the
# times in Design Properties, a design left alone, another design's tab,
# and the totals saved, carried over and added to
# (tools/ui-scripts/work-time.mitcad-ui says what each step does). The
# times' clock runs ten times as fast. The count itself, minute by minute,
# is app.unit's (app/tests/work_time.cpp).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-work-time-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-work-time.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/open-designs-list.json" --save "$work/Work time A.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
cp "$work/Work time A.mitcad" "$work/Work time B.mitcad"
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50 MITCAD_WORK_TIME_SCALE=10
export MITCAD_TEST_INPUT=$here/ui-scripts/work-time.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --chrome=floating --open "$work/Work time A.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.1
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the work time driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'the setting, the times, the tabs and the saved totals'

# The times shown, a line each: open, open in total, active, active in
# total (seconds of the times' clock).
mapfile -t times < <(sed -n \
  's/^Design Properties times: open \([0-9]*\) s of \([0-9]*\) s, active \([0-9]*\) s of \([0-9]*\) s$/\1 \2 \3 \4/p' "$UI_LOG")
[ "${#times[@]}" = 5 ] || { ui_fail "Design Properties showed the times ${#times[@]} times, not 5"; exit 1; }
printf 'times %s\n' "${times[@]}"
read -r open1 _ active1 _ <<< "${times[0]}"
read -r open2 _ active2 _ <<< "${times[1]}"
read -r openB _ activeB _ <<< "${times[2]}"
read -r open4 all4 active4 allActive4 <<< "${times[3]}"
read -r open5 all5 active5 allActive5 <<< "${times[4]}"

# expect_times <what> <arithmetic condition>
expect_times() {
  (($2)) || { ui_fail "$1: $2 does not hold"; exit 1; }
  echo "ok   $1"
}
expect_times 'worked on: active time, no more than open time' "active1 > 0 && active1 <= open1"
# 12 s are 120 s of the clock, each time rounded down.
expect_times 'left alone: the wait is open time only' "(open2 - open1) - (active2 - active1) >= 118"
expect_times 'work after the wait is active time again' "active2 > active1"
expect_times 'the second design counts its own times' "activeB > 0 && activeB <= openB && openB < open4"
# The 5 s in the second design, less than the idle time then.
expect_times 'in the background tab: open time only' "(open4 - open2) - (active4 - active2) >= 48"
expect_times 'one session: its totals are its times' "all4 == open4 && allActive4 == active4"
expect_times 'opened again: a session of its own' "open5 < open4 && active5 < active4 && active5 > 0"
expect_times 'opened again: the totals carried over and added to' \
  "all5 >= all4 + open5 && allActive5 >= allActive4 + active5"
ui_finish 'UI open and active time of a design'
