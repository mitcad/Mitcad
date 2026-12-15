#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJointHolder.cpp app/MainWindowActivate.cpp app/browser/JointHolderQuestion.cpp
# check-all sources: app/browser/JointHolderQuestion.hpp app/commands/JointCommands.cpp app/view/ViewController.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionVisibility.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/joints.rs core/model-api/src/joints.rs tools/cli
# check-all sources: tools/ui-scripts/joint-holder.mitcad-ui tools/ui-scripts/joint-holder.json
# check-all sources: tools/ui-scripts/joint-holder-reported.mitcad-ui
# check-all sources: app/framework/ViewGhosts.hpp app/framework/Command.hpp app/OcctViewer.cpp
# Joint's picks under another component than the active one (mitcad#1856,
# GitHub mitcad/Mitcad#344) through the real UI, the shared input script
# tools/ui-scripts/joint-holder.mitcad-ui (also run by the Windows and
# macOS wrappers) on a design that mitcad-cli makes
# (tools/ui-scripts/joint-holder.json), like the reported one: a roller
# sub-assembly with its own joint and rigid group beside a grounded frame,
# the roller active. A Joint from a roller part to the frame asks whether
# to make it in the root, which holds both picks; Make it in mounts the
# roller whole, the roller staying active. Don't ask again sets the
# preference (no question the next time); Preferences > Assembly sets it
# back to Ask, and Keep Roller keeps the joint in the roller, which refuses
# the frame's face. Last, Tube's and Frame's faces selected before Joint
# starts get the same question before the panel opens (mitcad#1864). Then,
# with the root active, Joint, As-Built Joint and Constraint Set
# between two parts of one sub-assembly (mitcad#2027, GitHub
# mitcad/Mitcad#457): side A's ghost covers only its own occurrence's
# bodies, B is picked beside it and the question offers the sub-assembly.
#
# Then, when the private test files have it (MITCAD_MITCAD_REPORTED,
# github-344), the reported design itself: with its roller active, a Joint
# from the roller's tube to a shaft of the frame asks, and Make it in mounts
# the roller, also when both are selected before Joint starts
# (tools/ui-scripts/joint-holder-reported.mitcad-ui).
#
# Time and limits (mitcad#4686). The whole test took 315-464 s in the
# bundle checks of 12.-13.12.2026, against the check's UI limit of 1800 s;
# the CPU time was close to the wall-clock time, so it is computation in
# the app, not waiting. Before, each part's driver had a count of 0.2 s
# sleeps (2700 and 2100), whose real length grows with the cost of starting
# `sleep` on a loaded machine; the reported part gave up at about 420 s of
# sleeps, and the test failed at 509 s in bundle-dev-848. Both failures
# seen (bundle-dev-848 and a check of 13.12.) stopped at the same step of
# the reported design: the panel opening after Make it in for the tube and
# the shaft selected before Joint, its first input logged and then nothing
# more from the app for the rest of the limit. That is where the input's
# activation, after its pick places, searches where a click would hit what
# the input refuses (the "Pick refused" lines of InputDef::refusedHint under
# MITCAD_LOG_PICKS): every face, edge and vertex shown, tried twice, with
# and without the view's finer test, on a design of about 50 bodies with
# many faces, on one thread under a software renderer, at each Joint
# input's activation, after the pick places' own search of the same kinds
# (the log falls silent there because the refused places are logged only
# once the search has ended). Neither script reads those
# lines, so the test leaves them out (MITCAD_LOG_REFUSED_PICKS=0), and the
# time goes to what the test checks. Now each part has a limit in
# wall-clock seconds, PART_LIMIT_GENERATED (600 s) and PART_LIMIT_REPORTED
# (900 s, about twice the slowest whole-test pass, for a check's load: two
# checks at once, the corpus on the same machine, a release build), both
# times MITCAD_TEST_TIME_SCALE (tools/test-time-scale.sh) and together
# within the check's UI limit. Each part prints its time and its three
# slowest driver steps (from the session log's timestamps), so the check
# logs show where the time goes; the reported part runs with the hang
# watchdog on (MITCAD_HANG_WATCHDOG_MS: "UI not responding" lines in the
# app's log), and a part over its limit prints the step it was in, how long
# ago the app last logged, and the app's threads (state, kernel wait, CPU
# over 3 s), which tell a computation that goes on from a thread that waits.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-joint-holder-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
# shellcheck source=tools/test-time-scale.sh
. "$here/test-time-scale.sh"
test_time_scale_read || exit 2
PART_LIMIT_GENERATED=$((600 * TIME_SCALE))
PART_LIMIT_REPORTED=$((900 * TIME_SCALE))
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-joint-holder.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/joint-holder.mitcad-ui
# No "Pick refused" lines: no step reads them, and their search took
# minutes at each Joint input of the reported design (see above).
export MITCAD_LOG_REFUSED_PICKS=0

# The current app's session log (timestamped lines, SessionLog.hpp).
session_log() {
  grep -m 1 '^Session log: ' "$UI_LOG" 2> /dev/null | sed 's/^Session log: //'
}

# step_times: each driver step's time in the session log, "<seconds>\t<step>",
# up to the next step; the last step as "last\t<seconds since it began>\t<step>".
step_times() {
  local log
  log=$(session_log)
  [ -n "$log" ] && [ -f "$log" ] || return 0
  awk -v now="$(date +%H:%M:%S.%3N)" '
    function seconds(clock, part) { split(clock, part, ":"); return part[1] * 3600 + part[2] * 60 + part[3] }
    function since(from, to) { return to >= from ? to - from : to - from + 86400 }
    $4 == "TestDriver:" && $5 == "line" {
      at = seconds($2)
      if (step != "") printf "%.1f\t%s\n", since(began, at), step
      began = at
      step = substr(substr($0, index($0, "TestDriver: ") + 12), 1, 110)
    }
    END { if (step != "") printf "last\t%.1f\t%s\n", since(began, seconds(now)), step }' "$log"
}

# slowest_steps WHAT: the three slowest driver steps of the part.
slowest_steps() {
  step_times | grep -v '^last' | sort -t "$(printf '\t')" -k1,1 -rn | head -3 |
    while IFS=$'\t' read -r took step; do
      echo "time   $1: $took s in $step"
    done
}

# app_threads: the app's threads that ran or were runnable in the last 3 s,
# and its main thread: the kernel's state and wait, and the CPU used.
app_threads() {
  local pid task tid stat rest ticks clock comm wchan state used
  local -a fields
  local -A before
  pid=$(ui_app_pid)
  [ -d "/proc/$pid/task" ] || { echo "       the app's process is gone"; return 0; }
  clock=$(getconf CLK_TCK 2> /dev/null || echo 100)
  for task in "/proc/$pid/task/"*; do
    stat=$(cat "$task/stat" 2> /dev/null) || continue
    rest=${stat##*) }
    read -r -a fields <<< "$rest"
    before[${task##*/}]=$((fields[11] + fields[12]))
  done
  sleep 3
  for task in "/proc/$pid/task/"*; do
    tid=${task##*/}
    stat=$(cat "$task/stat" 2> /dev/null) || continue
    rest=${stat##*) }
    read -r -a fields <<< "$rest"
    state=${fields[0]}
    ticks=$((fields[11] + fields[12] - ${before[$tid]:-0}))
    [ "$tid" = "$pid" ] || [ "$ticks" -gt 0 ] || [ "$state" = R ] || [ "$state" = D ] || continue
    comm=$(cat "$task/comm" 2> /dev/null)
    wchan=$(cat "$task/wchan" 2> /dev/null)
    used=$(awk -v t="$ticks" -v c="$clock" 'BEGIN { printf "%.2f", t / c }')
    echo "       thread $tid ${comm:-?}$([ "$tid" = "$pid" ] && echo ' (main)'): state $state," \
      "kernel wait ${wchan:-none}, $used s of CPU in 3 s"
  done | head -16
}

# part_timed_out WHAT: the part's driver over its limit: the FAIL line, the
# app's log's end without its pick places, then what the app was doing.
part_timed_out() {
  local last log quiet
  ui_fail_begin
  echo "FAIL: $1"
  grep -vE "^(Pick |\[(New|Thread|Detaching)|libthread_db|Using host|auto-load|debug_gdb_scripts)" "$UI_LOG" | tail -15
  last=$(step_times | grep '^last' | cut -f2-)
  [ -n "$last" ] && echo "       the driver's step: ${last#*$'\t'} (began ${last%%$'\t'*} s ago)"
  log=$(session_log)
  if [ -n "$log" ] && [ -f "$log" ]; then
    quiet=$(($(date +%s) - $(stat -c %Y "$log")))
    echo "       the app's last log line: $quiet s ago"
  fi
  grep -m 3 'UI not responding' "$UI_LOG" | sed 's/^/       /'
  app_threads
  slowest_steps "the steps before it"
  ui_keep_log
  ui_fail_end
}

# wait_part LIMIT WHAT TIMEOUT-TEXT: waits for the part's driver to end the
# app, up to LIMIT seconds, then prints the part's time and slowest steps.
wait_part() {
  local started=$SECONDS
  while kill -0 "$UI_RUNNER" 2> /dev/null; do
    [ $((SECONDS - started)) -lt "$1" ] || part_timed_out "$3 ($1 s)"
    sleep 0.5
  done
  echo "time   $2: $((SECONDS - started)) s (limit $1 s)"
  slowest_steps "$2"
}

"$cli" run "$here/ui-scripts/joint-holder.json" --save "$work/joint-holder.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/joint-holder.mitcad"
wait_part "$PART_LIMIT_GENERATED" 'the generated design' 'joint holder driver timed out'
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Joint component asked: The two picks are in Roller and in Frame.' 'the question names the picks'"'"' components'
ui_expect_log 'Joint component answer: make it in ' 'Make it in the root'
ui_expect_log 'Panel Joint notice: Joint goes into ' 'the panel says where the joint goes'
ui_expect_log ', which holds the picks' 'OK made the joint in the root'
ui_expect_log 'Preferences: when the picks are in another component holder' "Don't ask again set the preference"
ui_expect_log 'Joint component by the preference: ' 'the next joint asked nothing'
ui_expect_log 'Preferences: when the picks are in another component ask' 'Preferences set it back to Ask'
ui_expect_log 'Joint component answer: keep Roller' 'asked again, Keep Roller'
ui_expect_log 'Panel Joint error: Select geometry inside Roller, the component the joint goes into.' \
  'kept in Roller, the frame'"'"'s face is refused'
ui_expect_log 'Joint component of the selection made before it: 2 pick(s)' 'the selection made before Joint is asked about'
ui_expect_log 'View ghosts: only O6/O7 (1 body)' 'side A inside the sub-assembly ghosts only its own body'
ui_expect_log 'View ghosts: only O6 (1 body)' "the sub-assembly's own body ghosts only itself"
ui_expect_log 'Joint component answer: make it in Carrier' 'Make it in the sub-assembly that holds both'
ui_expect_log 'As-Built Joint component answer: make it in Carrier' 'As-Built Joint asks for the sub-assembly'
ui_expect_log 'Constraint Set component answer: make it in Carrier' 'Constraint Set asks for the sub-assembly'
ui_expect_log 'TestDriver: done' 'the joint goes into the component that holds its picks'
UI_RUNNER=""

# The reported design (GitHub mitcad/Mitcad#344; under
# MITCAD_MITCAD_REPORTED, never committed).
REPORTED_ZIP=""
if [ -n "${MITCAD_MITCAD_REPORTED:-}" ]; then
  REPORTED_ZIP=$(find "$MITCAD_MITCAD_REPORTED/github-344" -maxdepth 1 -name '*.zip' 2> /dev/null | sort | head -1)
fi
if [ -n "$REPORTED_ZIP" ] && command -v unzip > /dev/null; then
  echo "--- The reported design of GitHub #344: the roller mounted from its own activation"
  mkdir -p "$work/reported"
  unzip -o -q "$REPORTED_ZIP" -d "$work/reported" || ui_fail "the reported design's zip"
  REPORTED=$(find "$work/reported" -name '*.mitcad' | sort | head -1)
  [ -n "$REPORTED" ] || ui_fail "no design in the reported zip"
  export MITCAD_TEST_INPUT=$here/ui-scripts/joint-holder-reported.mitcad-ui
  # A UI thread that stops answering logs it (HangWatchdog.hpp), with room
  # for the slow steps of a software renderer.
  export MITCAD_HANG_WATCHDOG_MS=20000
  UI_WINDOW_WAIT=180 ui_start_app --ui=qt --no-mcp --open "$REPORTED"
  wait_part "$PART_LIMIT_REPORTED" 'the reported design' 'the reported design'"'"'s driver timed out'
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  ui_expect_log 'Joint component asked: ' 'asked for the reported roller'
  ui_expect_log 'Joint component answer: make it in ' 'Make it in the component that holds both'
  ui_expect_log ', which holds the picks' 'the roller mounted by a joint in the root'
  ui_expect_log 'Joint component of the selection made before it: 2 pick(s)' 'asked for the tube and the shaft selected before Joint'
  ui_expect_log 'TestDriver: done' 'the reported mount succeeds through the question'
  UI_RUNNER=""
else
  echo "skip the reported design of GitHub #344 (MITCAD_MITCAD_REPORTED, unzip)"
fi
ui_finish 'UI the component that holds the joint'"'"'s picks'
