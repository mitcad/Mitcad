#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The desktop's two ways into a large reported .f3z package (mitcad#5976):
# File > Open and File > Import, on a hidden Xvfb display: a diagnosis
# script, not a test. No ctest or UI test run starts it (its name is not a
# tools/ui-*-test.sh): the package (34 linked designs, 439 MB) takes up to
# 20 GB and hours. Run it by hand or as an approved diagnosis run, under the
# reported cap, in a systemd scope of its own:
#
#   systemd-run --user --scope -p MemoryMax=20G -p MemorySwapMax=4G -- \
#     tools/f3d-package-memory-desktop.sh [open|import|both]
#
# The package is the one of MitCad Cloud report #2279 (never committed),
# found by its content id (the first 8 hex digits of its SHA-256) in
# cloud-2279/ under MITCAD_MITCAD_REPORTED, else anywhere under it, or given
# as F3D_PACKAGE. Skipped without it.
#
# - open: File > Open of the package in an empty window;
# - import: File > Import of it into the demo design (Where to Import:
#   Into This Design, a component of it).
#
# Each way passes when the import finishes (its report, then the design or
# component) or ends with a failure the application reports (Could not
# import), the application still running. It fails when the application
# or the import process is killed or crashes (the system's out-of-memory
# kill of the import process reads as a reported failure in the window, so
# the scope's count of kills is compared too), or the import does not end
# within DESKTOP_WAIT seconds (default 14400). A failed import must leave
# the design open as it was: no "Imported" line, the window's title
# unchanged.
#
# The dialogs on the way are answered as a user who takes the defaults:
# Where to Import with Into This Design, Keep the Imported Bodies? with
# Keep, a document the package refers to and does not hold with Skip. Each
# answer is printed.
#
# Every second from the import's first line in the log, and when the import
# asks about its bodies, it measures the memory of the application and of
# every process it started (their resident memory together, and the largest)
# with the phase the application logged last, and every DESKTOP_SAMPLE seconds
# (default 30) how long the application took to answer (ui_sync, a freeze
# when it does not answer within 120 s). At the end it prints the peak, its
# phase, the longest answer, the import process's own tries, retries and
# peak with its phase ("Import run of" in the log, mitcad#6684) and, in a
# scope of its own, the scope's memory.peak (since the scope started: with
# both, run each way in a scope of its own to tell their peaks apart) and
# its out-of-memory kills (memory.events). The log and the scratch files
# stay in build/f3d-package-memory-desktop.*/, or in F3D_DESKTOP_WORK, a
# folder that is there.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
ways=${1:-both}
case $ways in open | import | both) ;; *)
  echo "usage: $0 [open|import|both]" >&2
  exit 2
  ;;
esac

# find_package: the package's path, or nothing.
find_package() {
  local top file
  [ -n "${F3D_PACKAGE:-}" ] && { echo "$F3D_PACKAGE"; return; }
  [ -d "${MITCAD_MITCAD_REPORTED:-}" ] || return
  for top in "$MITCAD_MITCAD_REPORTED/cloud-2279" "$MITCAD_MITCAD_REPORTED"; do
    [ -d "$top" ] || continue
    while IFS= read -r file; do
      if [ "$(sha256sum "$file" | cut -c1-8)" = 6bdba0b1 ]; then
        echo "$file"
        return
      fi
    done < <(find "$top" -type f -iname '*.f3z' 2> /dev/null | sort)
  done
}

package=$(find_package)
if [ -z "$package" ] || [ ! -f "$package" ]; then
  echo "skip: the reported package (MITCAD_MITCAD_REPORTED/cloud-2279) is not here"
  exit 0
fi
name=$(basename "$package")

. "$here/ui-test-lib.sh"
# New and Open replace the design, as File > Open is reported.
ui_open_in_current_window
mkdir -p "$root/build"
work=${F3D_DESKTOP_WORK:-}
[ -n "$work" ] || work=$(mktemp -d "$root/build/f3d-package-memory-desktop.XXXXXX")
trap 'ui_cleanup' EXIT
wait_limit=${DESKTOP_WAIT:-14400}
sample=${DESKTOP_SAMPLE:-30}
failures=0

# scope_dir: this script's cgroup v2 folder when it runs in a scope of its
# own (systemd-run --scope), else nothing.
scope_dir() {
  local path
  path=$(sed -n 's/^0:://p' /proc/self/cgroup 2> /dev/null)
  case $path in *.scope) [ -d "/sys/fs/cgroup$path" ] && echo "/sys/fs/cgroup$path" ;; esac
}
scope=$(scope_dir)

# resident pid...: the resident memory of the processes in bytes, each.
resident() {
  local pid
  for pid in "$@"; do
    awk '/^VmRSS:/ { print $2 * 1024 }' "/proc/$pid/status" 2> /dev/null
  done
}

# gib bytes: a size in GiB to a tenth.
gib() { awk -v b="$1" 'BEGIN { printf "%.1f GiB", b / 1073741824 }'; }

# processes pid: the process and every one it started, at any depth (the
# application's import process; not ui_app_pid, which is the process's first
# child, so the import process itself while one runs).
processes() {
  local child
  echo "$1"
  for child in $(pgrep -P "$1" 2> /dev/null); do processes "$child"; done
}

# kills: the scope's out-of-memory kills so far, 0 outside one.
kills() {
  local count=""
  [ -n "$scope" ] && count=$(awk '$1 == "oom_kill" { print $2 }' "$scope/memory.events" 2> /dev/null)
  echo "${count:-0}"
}

# new_log: the application's log since the mark.
new_log() { tail -n +$((UI_MARK + 1)) "$UI_LOG"; }

# logged text...: how many lines since the mark have one of the texts.
logged() {
  local text patterns=()
  for text in "$@"; do patterns+=(-e "$text"); done
  new_log | grep -cF "${patterns[@]}"
}

# last_logged text...: the last such line.
last_logged() {
  local text patterns=()
  for text in "$@"; do patterns+=(-e "$text"); done
  new_log | grep -F "${patterns[@]}" | tail -1
}

# fail way text: a problem, counted.
fail() {
  echo "FAIL $1: $2"
  failures=$((failures + 1))
}

# The import's ends that are no success, as the application logs them: its
# error, a cancel, the design it made not read or not inserted.
ends=("Import of $name failed: " "Import of $name cancelled" "Opening the imported $name cancelled"
  "Import into this design: $name not ")

# measure: the memory now, and the peak with the phase the application logged
# last (wait_for_end's own variables). Only once the import has logged a
# phase: the application's memory before it (the file dialog, Where to
# Import) is none of the import's, and as the peak it would have no phase.
measure() {
  local pids sum largest phase
  phase=$(new_log | grep -E '^(Import |Computing )' | tail -1)
  [ -n "$phase" ] || return
  pids=$(processes "$UI_RUNNER" | tr '\n' ' ')
  # shellcheck disable=SC2086 # (several pids)
  read -r sum largest < <(resident $pids |
    awk '{ s += $1; if ($1 > m) m = $1 } END { printf "%d %d\n", s, m }')
  if [ "${sum:-0}" -gt "$peak_sum" ]; then
    peak_sum=$sum
    peak_phase=$phase
  fi
  [ "${largest:-0}" -gt "$peak_largest" ] && peak_largest=$largest
}

# answer_dialogs way: the dialogs the import waits in, answered with their
# defaults once each (they are counted by the application's log).
places=0 choices=0 questions=0 skips=0
answer_dialogs() {
  if [ "$(logged "Where to Import dialog opened: $name")" -gt "$places" ]; then
    places=$((places + 1))
    ui_focus_dialog '^Where to Import$'
    ui_key Return
    ui_focus_main
    echo "note $1: Where to Import answered Into This Design"
  fi
  if [ "$(logged "Import Design dialog opened: $name")" -gt "$choices" ]; then
    choices=$((choices + 1))
    ui_focus_dialog '^Import Design$'
    ui_key Return
    ui_focus_main
    echo "note $1: Import Design answered Preserve geometry"
  fi
  if [ "$(logged "Import of $name asks: ")" -gt "$questions" ]; then
    questions=$((questions + 1))
    # The import waits for the answer. A small one starts, asks and ends
    # between two of wait_for_end's measurements, so it is measured here.
    measure
    ui_focus_dialog '^Keep the Imported Bodies\?$'
    ui_key Return
    ui_focus_main
    echo "note $1: answered Keep: $(last_logged "Import of $name asks: ")"
  fi
  if [ "$(new_log | grep -c '^References dialog: .* version ')" -gt "$skips" ]; then
    skips=$((skips + 1))
    ui_focus_dialog '^Find '
    ui_key Escape
    ui_focus_main
    echo "note $1: skipped: $(new_log | grep '^References dialog: .* version ' | sed -n "${skips}p")"
  fi
}

# wait_for_end way title: from the path typed until the import of the
# package ends (or DESKTOP_WAIT passes), answering its dialogs and
# measuring memory and the application's answers; then checks how it ended.
# `title`: the window's title before.
wait_for_end() {
  local way=$1 title=$2 started now sampled=0 answer took failed tries
  local peak_sum=0 peak_largest=0 peak_phase="(none logged)" longest=0 frozen=0 ended="" before
  places=0 choices=0 questions=0 skips=0
  before=$(kills)
  started=$(date +%s)
  # (The file dialog had the keyboard: the sync key goes to the main window.)
  ui_focus_main
  while :; do
    now=$(date +%s)
    if [ "$(logged "Import report: $name:" "${ends[@]}")" -gt 0 ]; then
      ended=1
      break
    fi
    ui_crashed && break
    [ $((now - started)) -ge "$wait_limit" ] && break
    measure
    answer_dialogs "$way"
    if [ $((now - sampled)) -ge "$sample" ]; then
      sampled=$now
      answer=$(date +%s%N)
      UI_SYNC_WAIT=120 ui_sync > "$work/sync.txt"
      took=$((($(date +%s%N) - answer) / 1000000))
      [ "$took" -gt "$longest" ] && longest=$took
      grep -q "no answer" "$work/sync.txt" && frozen=$((frozen + 1))
    fi
    sleep 1
  done
  now=$(date +%s)
  echo "note $way: $((now - started)) s; peak $(gib "$peak_sum") (the application and its import process together; the largest process $(gib "$peak_largest")) while the log said: $peak_phase"
  echo "note $way: the longest answer to the sync key $longest ms; $frozen times no answer within 120 s"
  # (Not the peak's line, whose phase can be "<file>: try 1 starts" too.)
  tries=$(new_log | grep -F "Import run of $name: try " | grep -cE ": try [0-9]+ starts")
  echo "note $way: the import process: $tries tries, $((tries > 0 ? tries - 1 : 0)) retries; $(last_logged "Import run of $name: peak memory ")"
  if [ -n "$scope" ]; then
    echo "note $way: the scope's memory.peak $(gib "$(cat "$scope/memory.peak" 2> /dev/null || echo 0)") since it started, memory.max $(cat "$scope/memory.max" 2> /dev/null), events: $(tr '\n' ' ' < "$scope/memory.events" 2> /dev/null)"
    [ "$(kills)" -gt "$before" ] && fail "$way" "the system killed a process at the scope's memory limit"
  else
    echo "note $way: not in a systemd scope of its own: no cap, no memory.peak"
  fi
  if [ -z "$ended" ]; then
    if ui_crashed; then
      fail "$way" "the application ended or crashed during the import"
    else
      fail "$way" "the import did not end within $wait_limit s"
    fi
    return 1
  fi
  [ "$frozen" -gt 0 ] && fail "$way" "the application did not answer $frozen times"
  failed=$(last_logged "${ends[@]}")
  if [ -n "$failed" ]; then
    # Its process killed or crashed is no failure of the import's own.
    case $failed in
      *"the import process stopped"*) fail "$way" "$failed" ;;
      *) echo "note $way: a controlled failure: $failed" ;;
    esac
    # Its message, then the design as before.
    case $failed in
      *cancelled) ;;
      *)
        ui_focus_dialog '^Import$'
        ui_key Escape
        ;;
    esac
    ui_focus_main
    [ "$(logged "Imported $name")" -gt 0 ] && fail "$way" "the failed import changed the design"
    [ "$(ui_window_title)" = "$title" ] || fail "$way" "the window's title is '$(ui_window_title)', '$title' before"
    return 0
  fi
  echo "note $way: $(last_logged "Import report: $name:")"
  ui_focus_dialog '^Import Report$'
  ui_key Return
  ui_focus_main
  ui_expect_new "Imported $name" "$way: the package came in" 600
  echo "note $way: $(new_log | grep -F "Imported $name" | head -3 | tr '\n' ' ')"
}

ui_start_display

if [ "$ways" = open ] || [ "$ways" = both ]; then
  echo "--- File > Open"
  ui_start_app --no-native-dialogs
  title=$(ui_window_title)
  ui_mark
  ui_step "File > Open the package (Ctrl+O)"  ui_key ctrl+o
  ui_type_path 'Open' "$package"
  wait_for_end open "$title"
  cp "$UI_LOG" "$work/open.log"
  ui_stop_app
fi

if [ "$ways" = import ] || [ "$ways" = both ]; then
  echo "--- File > Import"
  ui_start_app --demo --no-native-dialogs
  title=$(ui_window_title)
  ui_mark
  ui_step "File > Import the package"         ui_key alt+f
  ui_sync
  ui_key i
  ui_type_path 'Import' "$package"
  # (The demo has content: Where to Import asks, answer_dialogs.)
  wait_for_end import "$title"
  cp "$UI_LOG" "$work/import.log"
  ui_stop_app
fi

echo "note the logs: $work"
if [ "$failures" -gt 0 ]; then
  echo "FAIL: $failures problems (above)"
  exit 1
fi
echo "ok   each way ended by itself, finished or with a failure the application reports"
