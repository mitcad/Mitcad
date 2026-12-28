#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/TimelineHistoryList.cpp app/browser/TimelineHistoryList.hpp
# check-all sources: app/browser/BrowserPreferences.cpp app/browser/BrowserPreferences.hpp
# check-all sources: app/browser/BrowserRows.hpp app/browser/BrowserPanel.cpp app/browser/TimelineWidget.cpp
# check-all sources: app/view/ViewController.cpp app/view/PreferencesRestore.cpp
# check-all sources: tools/ui-scripts/history-row-spacing.mitcad-ui
# check-all sources: tools/ui-scripts/history-row-spacing-restart.mitcad-ui
# check-all sources: tools/ui-scripts/timeline-history-list.json tools/cli
# History list row spacing (mitcad#4121, GitHub mitcad/Mitcad#1384) through
# the real UI, in the Floating and the Docked layout, on the History list's
# design (tools/ui-scripts/timeline-history-list.json):
# tools/ui-scripts/history-row-spacing.mitcad-ui shows the History list,
# at Standard, then sets Preferences › Browser and Timeline › History list
# row spacing to Comfortable (rows higher than at Standard) and Compact
# (rows lower, in timeline order, the Browser's spacing unchanged; a
# stepped drag of the marker visits the boundaries one row at a time);
# after a restart history-row-spacing-restart.mitcad-ui finds the
# list at Compact, the rows as high as before the restart, and Restore
# Defaults for Browser and Timeline sets Standard again. The heights come
# from the log: "History list row spacing <spacing>: rows <n> px high".
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-history-row-spacing-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-history-row-spacing.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
"$cli" run "$here/ui-scripts/timeline-history-list.json" --save "$work/timeline-history-list.mitcad" || exit 1
ui_start_display

# run_script <script> <layout>: the script in that layout on the design,
# until its end.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp "--chrome=$2" --open "$work/timeline-history-list.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "history row spacing driver timed out ($1, $2)"; exit 1; }
  wait "$UI_RUNNER" || { grep -n "TestDriver" "$UI_LOG" | tail -20 >&2; ui_fail "the driver failed ($1, $2)"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$2: $1 ran to its end"
}

# height <spacing>: the last logged height of the History list's rows at
# that spacing.
height() {
  grep -E "^History list row spacing $1: rows [0-9]+ px high$" "$UI_LOG" | tail -1 |
    sed -E 's/.*rows ([0-9]+) px high$/\1/'
}

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "--- the $layout layout"
  # Fresh settings: the strip and every spacing at its default.
  mkdir -p "$UI_CONFIG/Mitcad"
  : > "$UI_CONFIG/Mitcad/Mitcad.conf"
  run_script history-row-spacing "$layout"
  standard=$(height standard)
  compact=$(height compact)
  comfortable=$(height comfortable)
  [ -n "$standard" ] && [ -n "$compact" ] && [ -n "$comfortable" ] ||
    ui_fail "$layout: a row height is not logged (standard '${standard}', compact '${compact}', comfortable '${comfortable}')"
  [ "$compact" -lt "$standard" ] && [ "$standard" -lt "$comfortable" ] ||
    ui_fail "$layout: rows $compact, $standard and $comfortable px high at Compact, Standard and Comfortable"
  echo "ok   $layout: rows $compact px high at Compact, $standard at Standard, $comfortable at Comfortable"
  ui_expect_log 'History marker dragged to 1' "$layout: the marker stepped one row at a time at Compact"
  run_script history-row-spacing-restart "$layout"
  kept=$(height compact)
  [ "$kept" = "$compact" ] ||
    ui_fail "$layout: after the restart the rows are ${kept:-not logged} px high at Compact, before it $compact"
  echo "ok   $layout: Compact kept for the next start, rows $kept px high"
  ui_expect_log 'Preferences: restore defaults, current group: browser' \
    "$layout: Restore Defaults for Browser and Timeline"
done
ui_finish 'UI History list row spacing'
