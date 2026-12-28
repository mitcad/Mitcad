# shellcheck shell=bash
# SPDX-License-Identifier: MIT
# Shared by tools/ui-motion-relief-test.sh and
# tools/ui-motion-relief-reported-test.sh (mitcad#7385): one run of the app on
# $work/design.mitcad with MITCAD_VIEWPORT_MOTION, and the "View navigation
# cost" lines of its navigations.

# motion_run NAME MOTION SCRIPT SECONDS [app arguments]
motion_run() {
  local name=$1 script=$3 limit=$4
  export MITCAD_VIEWPORT_MOTION=$2
  shift 4
  echo "=== $name"
  export MITCAD_TEST_WORK=$work/$name
  mkdir -p "$MITCAD_TEST_WORK"
  cp "$work/design.mitcad" "$MITCAD_TEST_WORK/design.mitcad"
  export MITCAD_TEST_INPUT=$script
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$MITCAD_TEST_WORK/design.mitcad"
  for _ in $(seq 1 $((limit * 5))); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { ui_fail "$name: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: the camera path"
  # Every navigation's timing and cost, for the report.
  grep -E '^View (navigation (timing|cost)|drawn in full after its motion): ' "$UI_LOG" | sed 's/^/     /'
}

# motion_cost KIND N: the cost line of the N-th navigation of that kind.
motion_cost() {
  grep -A1 -E "^View navigation timing: $1, " "$UI_LOG" | grep '^View navigation cost: ' | sed -n "${2}p"
}

# motion_part LINE full|lighter: "<frames> <ms each> <body draws>" of it.
motion_part() {
  sed -nE "s/.*[ ;]([0-9]+) $2 frame\\(s\\), ([0-9.]+) ms each \\([^)]*\\), ([0-9]+) body draws.*/\\1 \\2 \\3/p" <<< " $1"
}

# motion_compare NAME FULL LIGHTER TIMES: the lighter frames of one line drew
# at most 1/TIMES of the passes of the other's full frames, in less time each.
motion_compare() {
  local full lighter
  full=$(motion_part "$2" full)
  lighter=$(motion_part "$3" lighter)
  [ -n "$full" ] || { ui_fail "$1: no full frames in the run drawn in full: $2"; exit 1; }
  [ -n "$lighter" ] || { ui_fail "$1: no lighter frames: $3"; exit 1; }
  [ -z "$(motion_part "$2" lighter)" ] || { ui_fail "$1: lighter frames in the run drawn in full: $2"; exit 1; }
  echo "     full (frames, ms each, body draws): $full; lighter: $lighter"
  awk -v times="$4" '{ exit !($3 > 0 && $6 > 0 && $6 * times <= $3) }' <<< "$full $lighter" ||
    { ui_fail "$1: the lighter frames drew the bodies in too many passes"; exit 1; }
  awk '{ exit !($5 < $2) }' <<< "$full $lighter" ||
    { ui_fail "$1: the lighter frames took no less time"; exit 1; }
  echo "ok   $1: lighter frames in fewer passes and less time"
}
