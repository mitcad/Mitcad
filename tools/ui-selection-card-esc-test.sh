#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowJobs.cpp app/MainWindow.cpp app/framework/DocumentSession.cpp
# check-all sources: app/framework/SelectionPasses.hpp
# check-all sources: app/files/Autosave.cpp app/files/MainWindowAutosave.cpp tools/cli
# check-all sources: tools/ui-scripts/selection-card-esc.mitcad-ui tools/ui-scripts/selection-through-bodies.json
# Esc while the selection card's values are read (mitcad#6488, GitHub
# mitcad/Mitcad#1799): it clears the selection, also when the autosave timer
# or another action needs the document meanwhile. On the reported assembly
# the timer came while the values of 632 bodies were read; the window opened
# a progress dialog over itself, and the Esc on its way to the window was
# dropped. The steps are tools/ui-scripts/selection-card-esc.mitcad-ui's;
# Esc is pressed here, as a real key, since a key the input script sends
# reaches the window past the queue in which a user's key waits. A pick queued
# while the highlights of the one before wait for the reads is there too
# (mitcad#7748, GitHub mitcad/Mitcad#2069).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-selection-card-esc-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-selection-card-esc.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_AUTOSAVE_SECONDS=2
export MITCAD_TEST_INPUT=$here/ui-scripts/selection-card-esc.mitcad-ui
"$cli" run "$here/ui-scripts/selection-through-bodies.json" --save "$work/block.mitcad" || exit 1

# esc_after "line" "when": Esc pressed once the log has the line (90 s at
# most: the application's start may be in it).
esc_after() {
  for _ in $(seq 1 900); do
    grep -qF -- "$1" "$UI_LOG" && break
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.1
  done
  grep -qF -- "$1" "$UI_LOG" || ui_fail "$2: '$1' not in the log"
  ui_key Escape
  echo "ok   Esc pressed $2"
}

ui_start_display
ui_start_app --ui=qt --no-mcp --open "$work/block.mitcad"
esc_after 'Autosave waits: the design is being read' 'while the autosave timer waits for the reads'
esc_after 'Computing selection card: waits to give way' 'while Fit waits for the reads'
for _ in $(seq 1 300); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail 'the input script timed out'
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'Esc cleared the selection both times, a second Fit and a second pick waited'
ui_finish "UI Esc while the selection card's values are read"
