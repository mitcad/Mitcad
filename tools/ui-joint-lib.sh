# SPDX-License-Identifier: MIT
# The parts that the joint tests on mitcad-cli's designs and those on the
# reported ones share, for tests that source ui-test-lib.sh first; this file
# is not a script. Each reported design has a test of its own, which exits 77
# without it:
#   ui-joint-test.sh, ui-joint-reported-test.sh
#   ui-joint-holder-test.sh, ui-joint-holder-reported-test.sh
#   ui-joint-slide-axis-test.sh, ui-joint-slide-axis-reported-test.sh
#   ui-jointed-component-sketch-test.sh,
#   ui-jointed-component-sketch-reported-test.sh

# --- The reported designs, under MITCAD_MITCAD_REPORTED (never committed).

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

# reported_missing folder: the test skipped, as the check counts exit 77.
reported_missing() {
  echo "skipped: the reported design of the private test files is not here (MITCAD_MITCAD_REPORTED/$1)"
  exit 77
}

# reported_by_id folder archive design work: sets REPORTED to the report's
# design, found by its content id as it is or in the report's archive, which
# is unpacked in <work>/unpacked. Without the design the test is skipped, or
# fails when the folder has an archive or a design, but neither of these.
reported_by_id() {
  local reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/$1" candidate
  REPORTED=""
  mkdir -p "$4/unpacked"
  for candidate in "$reported"/*.zip; do
    if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = "$2" ]; then
      (cd "$4/unpacked" && cmake -E tar xf "$candidate") || ui_fail 'the reported archive was not unpacked'
      break
    fi
  done
  while IFS= read -r candidate; do
    [ "$(content_id "$candidate")" = "$3" ] && { REPORTED=$candidate; break; }
  done < <(find "$4/unpacked" "$reported" -name '*.mitcad' 2> /dev/null | sort)
  [ -n "$REPORTED" ] && return
  if [ -n "$(find "$reported" -maxdepth 1 -type f \( -name '*.zip' -o -name '*.mitcad' \) 2> /dev/null)" ]; then
    ui_fail "the test files' folder of the report holds neither the archive $2 nor the design $3"
  fi
  reported_missing "$1"
}

# reported_in_zip folder work: sets REPORTED to the first design of the
# folder's first zip, unpacked in <work>/unpacked; without one the test is
# skipped.
reported_in_zip() {
  local archive=""
  if [ -n "${MITCAD_MITCAD_REPORTED:-}" ]; then
    archive=$(find "$MITCAD_MITCAD_REPORTED/$1" -maxdepth 1 -name '*.zip' 2> /dev/null | sort | head -1)
  fi
  [ -n "$archive" ] || reported_missing "$1"
  mkdir -p "$2/unpacked"
  (cd "$2/unpacked" && cmake -E tar xf "$archive") || ui_fail "the reported design's zip was not unpacked"
  REPORTED=$(find "$2/unpacked" -name '*.mitcad' | sort | head -1)
  [ -n "$REPORTED" ] || ui_fail 'no design in the reported zip'
}

# wait_opened file: waits up to 180 s for the app to have opened it.
wait_opened() {
  for _ in $(seq 1 900); do
    grep -qF -- "Opened $1" "$UI_LOG" && break
    sleep 0.2
  done
  ui_expect_log "Opened $1" "the reported design opened"
  ui_wait_idle
  ui_sync
}

# --- Animate: ui-joint-test.sh, ui-joint-reported-test.sh.

# animation_passes name: waits up to 20 s for three passes or more of
# <name>'s animation logged since the mark ("Animation of <name>: pass 2 down
# to -90 deg, 36 frames shown", mitcad#1790) and for frames shown on passes
# up and on passes down. Not on every pass: the animation keeps its time and
# skips the frames behind the clock, so where a frame takes longer than a
# pass (a software-drawn view on a busy machine) a pass can go by without one
# (mitcad#7274).
animation_passes() {
  local lines="" count=0 up=0 down=0
  for _ in $(seq 1 200); do
    lines=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Animation of $1: pass ")
    read -r count up down < <(awk '/ frames shown$/ { ++count }
      / up to .* frames shown$/ { up += $(NF - 2) }
      / down to .* frames shown$/ { down += $(NF - 2) }
      END { print count + 0, up + 0, down + 0 }' <<< "$lines")
    [ "$count" -ge 3 ] && [ "$up" -ge 1 ] && [ "$down" -ge 1 ] && break
    sleep 0.1
  done
  [ "$count" -ge 3 ] || ui_fail "$1: fewer than three passes in 20 s: '$lines'"
  { [ "$up" -ge 1 ] && [ "$down" -ge 1 ]; } ||
    ui_fail "$1: no frame shown on the passes one way in 20 s ($up up, $down down): '$lines'"
  echo "ok   $1 played back and forth: $count passes, $up frames shown up and $down down"
}

# animation_stopped name previews: Esc (pressed after the mark) stopped
# <name>'s animation: its last line says three passes or more with frames
# shown ("Animation of Joint1 stopped: Esc (3 passes; 130 frames in
# 5213 ms (intended 5200 ms): 127 shown, 0 previews)"), with no preview
# when `previews` is "none", and no pass is logged after it.
animation_stopped() {
  local line passes shown previews
  ui_expect_new "Animation of $1 stopped: Esc (" "Esc stops $1's animation"
  line=$(grep -F "Animation of $1 stopped: Esc (" "$UI_LOG" | tail -1)
  [[ $line =~ \(([0-9]+)\ passes\;\ ([0-9]+)\ frames\ in\ ([0-9]+)\ ms\ \(intended\ ([0-9]+)\ ms\):\ ([0-9]+)\ shown,\ ([0-9]+)\ previews\)$ ]] ||
    ui_fail "$1's animation logged no passes and frames: '$line'"
  passes=${BASH_REMATCH[1]} shown=${BASH_REMATCH[5]} previews=${BASH_REMATCH[6]}
  [ "$passes" -ge 3 ] && [ "$shown" -ge 1 ] || ui_fail "$1 stopped after $passes passes, $shown frames shown"
  if [ "$2" = none ] && [ "$previews" != 0 ]; then
    ui_fail "$1's animation computed $previews of its frames as previews"
  fi
  sleep 2 # longer than a pass
  awk -v stop="Animation of $1 stopped: Esc (" -v pass="Animation of $1: pass " \
    'found && index($0, pass) > 0 { after = 1 } index($0, stop) > 0 { found = 1; after = 0 } END { exit !after }' "$UI_LOG" &&
    ui_fail "$1's animation went on after Esc"
  echo "ok   $1 stopped: $passes passes, $shown frames shown, $previews previews, nothing after Esc"
}

# --- A driver script within its part's limit: the joint holder's tests.

# The current app's session log (timestamped lines, SessionLog.hpp).
session_log() {
  grep -m 1 '^Session log: ' "$UI_LOG" 2> /dev/null | sed 's/^Session log: //'
}

# current_step: the driver's step in progress, "<seconds since it began>\t
# <step>", from the session log's timestamps: a step that has not ended has
# no slow-step line yet.
current_step() {
  local log
  log=$(session_log)
  [ -n "$log" ] && [ -f "$log" ] || return 0
  awk -v now="$(date +%H:%M:%S.%3N)" '
    function seconds(clock, part) { split(clock, part, ":"); return part[1] * 3600 + part[2] * 60 + part[3] }
    function since(from, to) { return to >= from ? to - from : to - from + 86400 }
    $4 == "TestDriver:" && $5 == "line" {
      began = seconds($2)
      step = substr(substr($0, index($0, "TestDriver: ") + 12), 1, 110)
    }
    END { if (step != "") printf "%.1f\t%s\n", since(began, seconds(now)), step }' "$log"
}

# slowest_steps: the driver's five slowest steps, from its own lines for the
# steps over 1 s in the app's log ("TestDriver: slow step <script>:<line>
# (<s> s): <step>", mitcad#5740).
slowest_steps() {
  driver_steps | sort -t "$(printf '\t')" -k1,1 -rn | awk -F '\t' 'NR <= 5 { print "       slow step: " $1 " s in " $2 }'
}

# driver_steps: the driver's steps over 1 s in the app's log, "<s>\tline
# <line>: <step>" each (-a: a log with a byte that is no text is read as
# text all the same).
driver_steps() {
  grep -a '^TestDriver: slow step ' "$UI_LOG" 2> /dev/null |
    sed -nE 's/^TestDriver: slow step [^ ]*:([0-9]+) \(([0-9.]+) s\): (.*)$/\2\tline \1: \3/p'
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
  last=$(current_step)
  [ -n "$last" ] && echo "       the driver's step: ${last#*$'\t'} (began ${last%%$'\t'*} s ago)"
  log=$(session_log)
  if [ -n "$log" ] && [ -f "$log" ]; then
    quiet=$(($(date +%s) - $(stat -c %Y "$log")))
    echo "       the app's last log line: $quiet s ago"
  fi
  grep -m 3 'UI not responding' "$UI_LOG" | sed 's/^/       /'
  app_threads
  slowest_steps
  ui_keep_log
  ui_fail_end
}

# wait_part LIMIT TIMEOUT-TEXT: waits for the part's driver to end the app,
# up to LIMIT seconds.
wait_part() {
  local started=$SECONDS
  while kill -0 "$UI_RUNNER" 2> /dev/null; do
    [ $((SECONDS - started)) -lt "$1" ] || part_timed_out "$2 ($1 s)"
    sleep 0.5
  done
}

# --- The slide arrow: the slide axis tests.

# last_arrow COMMAND: the last slide arrow COMMAND's preview showed,
# "Slide <axis>: x,y,z".
last_arrow() {
  grep -F "Preview marker direction $1 Slide " "$UI_LOG" | tail -1 | sed "s/^.* $1 //"
}

# --- A driver script to its end: the jointed component's sketch tests.

# run_script script design: the input script on the design, to its end.
run_script() {
  export MITCAD_TEST_INPUT=$1
  ui_start_app --ui=qt --no-mcp --open "$2"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'jointed component sketch driver timed out'; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
}
