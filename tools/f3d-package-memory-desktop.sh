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
# - import: File > Import of it into the demo design (a new component when
#   Where to Import asks).
#
# Each way passes when the import finishes (its report, then the design or
# component) or ends with a failure the application reports (Could not
# import), the application still running, and fails when the application
# or the import process is killed or crashes, or the import does not end
# within DESKTOP_WAIT seconds (default 14400). A failed import must leave
# the design open as it was: no "Imported" line, the window's title
# unchanged. Every 30 s it measures the memory of the application and its
# import process (their resident memory together, and the largest) with the
# phase the application logged last, and how long the application took to
# answer (ui_sync, a freeze when it does not answer within 120 s); at the
# end it prints the peak, its phase, the longest answer and, in a scope of
# its own, the scope's memory.peak and its out-of-memory kills
# (memory.events). The log and the scratch files stay in
# build/f3d-package-memory-desktop.*/.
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
work=$(mktemp -d "$root/build/f3d-package-memory-desktop.XXXXXX")
trap 'ui_cleanup' EXIT
wait_limit=${DESKTOP_WAIT:-14400}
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

# wait_for_end way title: waits until the import of the package ends (or
# DESKTOP_WAIT passes), measuring memory and the application's answers;
# then checks how it ended. `title`: the window's title before.
wait_for_end() {
  local way=$1 title=$2 started now app workers sum largest phase answer took
  local peak_sum=0 peak_largest=0 peak_phase="(none)" longest=0 frozen=0 ended=""
  started=$(date +%s)
  while :; do
    now=$(date +%s)
    if grep -qF -e "Import report: $name:" -e "Import of $name failed:" -e "Import of $name canceled" \
      < <(tail -n +$((UI_MARK + 1)) "$UI_LOG"); then
      ended=1
      break
    fi
    ui_crashed && break
    [ $((now - started)) -ge "$wait_limit" ] && break
    app=$(ui_app_pid)
    workers=$(pgrep -f -- "--import-worker" 2> /dev/null | tr '\n' ' ')
    # shellcheck disable=SC2086 # (several pids)
    read -r sum largest < <(resident "$app" $workers |
      awk '{ s += $1; if ($1 > m) m = $1 } END { printf "%d %d\n", s, m }')
    phase=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Import of $name" | tail -1)
    if [ "${sum:-0}" -gt "$peak_sum" ]; then
      peak_sum=$sum
      peak_phase=${phase:-(none logged)}
    fi
    [ "${largest:-0}" -gt "$peak_largest" ] && peak_largest=$largest
    answer=$(date +%s%N)
    UI_SYNC_WAIT=120 ui_sync > "$work/sync.txt"
    took=$((($(date +%s%N) - answer) / 1000000))
    [ "$took" -gt "$longest" ] && longest=$took
    grep -q "no answer" "$work/sync.txt" && frozen=$((frozen + 1))
    sleep 30
  done
  now=$(date +%s)
  echo "note $way: $((now - started)) s; peak $(gib "$peak_sum") (the application and its import process together; the largest process $(gib "$peak_largest")) while the log said: $peak_phase"
  echo "note $way: the longest answer to the sync key $longest ms; $frozen times no answer within 120 s"
  if [ -n "$scope" ]; then
    echo "note $way: the scope's memory.peak $(gib "$(cat "$scope/memory.peak" 2> /dev/null || echo 0)"), memory.max $(cat "$scope/memory.max" 2> /dev/null), events: $(tr '\n' ' ' < "$scope/memory.events" 2> /dev/null)"
  else
    echo "note $way: not in a systemd scope of its own: no cap, no memory.peak"
  fi
  if [ -z "$ended" ]; then
    if ui_crashed; then
      echo "FAIL $way: the application ended or crashed during the import"
    else
      echo "FAIL $way: the import did not end within $wait_limit s"
    fi
    failures=$((failures + 1))
    return 1
  fi
  [ "$frozen" -gt 0 ] && { echo "FAIL $way: the application did not answer $frozen times"; failures=$((failures + 1)); }
  if grep -qF "Import of $name failed:" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG"); then
    echo "note $way: a controlled failure: $(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Import of $name failed:" | tail -1)"
    sleep 2
    if grep -qF "Imported $name" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG"); then
      echo "FAIL $way: the failed import changed the design"
      failures=$((failures + 1))
    fi
    [ "$(ui_window_title)" = "$title" ] || { echo "FAIL $way: the window's title is '$(ui_window_title)', '$title' before"; failures=$((failures + 1)); }
    ui_key Escape
    ui_focus_main
    return 0
  fi
  if grep -qF "Import report: $name:" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG"); then
    echo "note $way: $(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Import report: $name:" | tail -1)"
    ui_focus_dialog '^Import Report$'
    ui_key Return
    ui_focus_main
    ui_expect_new "Imported $name" "$way: the package came in" 600
    echo "note $way: $(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Imported $name" | head -3 | tr '\n' ' ')"
  fi
}

ui_start_display

if [ "$ways" = open ] || [ "$ways" = both ]; then
  echo "--- File > Open"
  ui_start_app --no-native-dialogs
  title=$(ui_window_title)
  ui_mark
  ui_step "File > Open the package (Ctrl+O)"  ui_key ctrl+o
  ui_type_path 'Open' "$package"
  ui_expect_new "Import of $name started" "the import runs in its own process" 300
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
  # The demo has content: Where to Import may ask (a new component).
  for _ in $(seq 1 300); do
    if grep -qF "Import place dialog opened: $name" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG"); then
      ui_focus_dialog '^Where to Import$'
      ui_step "into a new component (Enter)"  ui_key Return
      break
    fi
    grep -qF "Import of $name started" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && break
    sleep 0.2
  done
  ui_focus_main
  ui_expect_new "Import of $name started" "the import runs in its own process" 300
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
