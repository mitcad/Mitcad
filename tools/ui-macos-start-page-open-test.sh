#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/MainWindowStart.cpp app/WindowManager.cpp app/DocumentFrame.cpp
# check-all sources: tools/ui-scripts/start-page-open.mitcad-ui tools/ui-scripts/start-page-open-card.mitcad-ui
# check-all sources: tools/ui-scripts/start-page-open-fixture.mitcad-ui tools/ui-scripts/start-page-open-two.mitcad-ui tools/cli
# New Design and a recent design's card on the Start page show their design
# (mitcad#3565, GitHub mitcad/Mitcad#1205) on macOS, through the shared
# scripts of tools/ui-start-page-open-test.sh (Linux) and
# tools/ui-windows-start-page-open-test.ps1 (Windows): two designs that
# mitcad-cli makes, in the recent list after start-page-open-fixture, then
# the Start tab in Floating in German (New Design first, then a card first)
# and in Docked in English.
# Usage: tools/ui-macos-start-page-open-test.sh <app> <mitcad-cli> <output directory>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" -ne 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> <output directory>" >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=240
export MITCAD_TEST_WORK=$UI_ROOT/files MITCAD_TEST_STEP_MS=100
mkdir -p "$MITCAD_TEST_WORK"
for name in a b; do
  "$cli" run "$here/ui-scripts/start-page.json" --save "$MITCAD_TEST_WORK/open-$name.mitcad" \
    >> "$UI_OUT/setup.log" 2>&1 || { cat "$UI_OUT/setup.log" >&2; echo "FAIL: open-$name.mitcad"; exit 1; }
done
ui_pass 'the designs are made'

# run name script arguments...: one start of MitCad with the shared steps.
run() {
  local name=$1 script=$2
  shift 2
  MITCAD_TEST_INPUT=$here/ui-scripts/$script ui_run_app "$name" --ui=qt --no-recovery --no-mcp "$@"
  ui_expect_log '^TestDriver: done' "$name: the steps"
  if grep -Eq '^TestDriver: FAIL' "$UI_LOG_FILE"; then
    ui_fail "$name: a failed driver assertion"
  fi
}

MITCAD_START_PAGE=0 run start-page-open-fixture start-page-open-fixture.mitcad-ui \
  --chrome=floating --open "$MITCAD_TEST_WORK/open-a.mitcad"
export MITCAD_START_PAGE=1
run start-page-open-floating start-page-open.mitcad-ui --chrome=floating --language de
ui_expect_log '^Start page chosen: Neue Konstruktion$' 'Floating, German: New Design (Neue Konstruktion) chosen'
run start-page-open-card start-page-open-card.mitcad-ui --chrome=floating --language de
ui_expect_log '^Start page chosen: open open-b\.mitcad$' 'Floating, German: a recent design at launch'
run start-page-open-docked start-page-open.mitcad-ui --chrome=docked
ui_expect_log '^Start page chosen: New Design$' 'Docked: New Design chosen'
# The reporter's sequence (mitcad#3821, GitHub mitcad/Mitcad#1308): two
# designs from Recent designs, each chosen again, their tabs closed.
run start-page-open-two start-page-open-two.mitcad-ui --chrome=floating --language de
ui_expect_log '^Start page left by an open of the design$' 'Floating, German: a design chosen again shows its tab'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: the Start page: New Design and a recent design show their design, Floating (German) and Docked'
