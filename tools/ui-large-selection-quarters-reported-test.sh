#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/MainWindow.cpp app/browser
# check-all sources: app/framework/Selection.cpp app/framework/Selection.hpp
# check-all sources: tools/ui-large-selection-lib.sh tools/ui-large-selection-test.sh
# Windows over the quarters of a large reported assembly (mitcad#5721,
# GitHub #1799): the reporter's archive under
# MITCAD_MITCAD_REPORTED/github-1799 (never committed; skipped without it),
# found by its content id (the first 8 hex digits of its SHA-256), its one
# design unpacked into the work folder. A large assembly of nested repeated
# components whose dense corner a window took: the quarters' windows, a
# replacement and Esc with the default filters, Unrestricted and Only
# Bodies, then the view navigated, timed, with the app's memory; each answer
# within UI_REPORTED_ANSWER_SECONDS (default 60: the slowest answer of a
# passing run under load was 18 s).
# The app runs as a user runs it, without the UI tests' logs of pick places
# and volumes, which nothing here reads: with MITCAD_LOG_PICKS the app picks
# at every place it tries for the origin's planes and axes each time the view
# comes to rest (MainWindow::logDatumPlaces). Over this design one such round
# took 133 s, and the orbit after the clear waited for the next one.
# The steps, the report (build/ui-large-selection-quarters-reported-report.txt)
# and what a slow or missing answer prints are those of
# tools/ui-large-selection-test.sh, which does the same on made designs and
# whose functions this test sources. A test of its own (mitcad#6178), as the
# design's opening and its answers take minutes.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-large-selection-quarters-reported-test.sh

source "$(dirname "$0")/ui-large-selection-test.sh"

# As a user runs it (above): ui-test-lib.sh, sourced there, sets both.
unset MITCAD_LOG_PICKS MITCAD_LOG_VOLUMES

REPORTED=""
if [ -n "${MITCAD_MITCAD_REPORTED:-}" ] && [ -d "$MITCAD_MITCAD_REPORTED/github-1799" ]; then
  for archive in "$MITCAD_MITCAD_REPORTED"/github-1799/*; do
    [ -f "$archive" ] || continue
    [ "$(sha256sum "$archive" | cut -c1-8)" = 16064891 ] || continue
    mkdir -p "$WORK/reported-1799"
    tar -xzf "$archive" -C "$WORK/reported-1799" ||
      ui_fail "the reported design of GitHub #1799 could not be unpacked"
    REPORTED=$(find "$WORK/reported-1799" -type f -name '*.mitcad' | sort | head -1)
  done
fi
if [ -z "$REPORTED" ]; then
  echo "skip the reported design of GitHub #1799 (MITCAD_MITCAD_REPORTED/github-1799)"
  echo "PASS: UI large selection, the reported design's quarters (skipped)"
  exit 0
fi

ui_start_display
echo "--- The reported design of GitHub #1799: windows over its quarters with each filter"
UI_WINDOW_WAIT=180 ui_start_app --open "$REPORTED"
for _ in $(seq 1 900); do
  grep -qF -- "Opened $REPORTED" "$UI_LOG" && break
  sleep 0.2
done
ui_expect_log "Opened $REPORTED" "the reported design opened"
ui_step "fit (F6)"                     ui_key F6
ui_wait_idle
ui_sync
# What a frame of the whole scene draws (mitcad#6488).
[ "$(scene_bodies)" -gt 0 ] || ui_fail "what a frame of the reported design draws was not logged"
for line in "$(grep '^View body objects: ' "$UI_LOG" | tail -1)" "$(grep '^View scene cost: ' "$UI_LOG" | tail -1)"; do
  echo "     $line"
  report "$line"
done
report "reported design of GitHub #1799 opened: memory $(memory | awk '{ printf "%d MB, peak %d MB", $1, $2 }')"
# Each answer within a minute (mitcad#5721): the slowest of a passing run
# under load was 18 s. A slower one fails, with the app's stacks (hung).
answer=${UI_REPORTED_ANSWER_SECONDS:-60}
select_all_and_clear "the reported design (default filters)" "$answer" quarters
ui_step "Unrestricted Selection (search)" ui_command "Unrestricted Selection"
ui_expect_log "Selection filters: unrestricted" "every filter on"
select_all_and_clear "the reported design (Unrestricted)" "$answer" quarters
ui_step "Select Only Bodies (search)"  ui_command "Select Only Bodies"
ui_expect_log "Selection filters: only Bodies" "only bodies"
select_all_and_clear "the reported design (Only Bodies)" "$answer" quarters
report "reported design at the end: memory $(memory | awk '{ printf "%d MB, peak %d MB", $1, $2 }')"
ui_crashed && ui_fail "the app ended over the reported design"
ui_stop_app

echo "report: $REPORT"
ui_finish "UI large selection, the reported design's quarters"
