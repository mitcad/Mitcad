#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/sketch/SketchPreferences.cpp app/sketch/SketchPreferences.hpp app/view/ViewController.cpp
# check-all sources: app/framework/TestDriverModel.cpp core/ffi/src/lib.rs core/model/src/document/browser.rs
# check-all sources: tools/ui-scripts/sketch-hide-used.mitcad-ui
# Preferences › Sketch › Hide a sketch when a feature uses it (mitcad#2393,
# GitHub mitcad/Mitcad#652; a choice since mitcad#3414, GitHub
# mitcad/Mitcad#1145) through the real UI, the input script
# tools/ui-scripts/sketch-hide-used.mitcad-ui, in an empty design: set to
# None, a rectangle sketched on XY and extruded keeps its sketch shown; set
# to Non-construction features, a second sketch hides when it is extruded,
# the first stays shown, and a third stays shown under a Plane Along Path.
# Once in the Floating layout, starting from the default All features, and
# once in the Docked layout, which starts with the Non-construction
# features the first run left saved (kept over a restart).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-hide-used-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sketch-hide-used.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-hide-used.mitcad-ui
ui_start_display

# hide_used_round layout start-index [app arguments]: the script in one
# layout; the choice shown when Preferences first opens is start-index.
hide_used_round() {
  echo "=== $1"
  export HIDE_USED_START=$2
  shift 2
  # (ui_start_app starts the log afresh: the checks below read this run's.)
  ui_start_app --ui=qt --no-mcp "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch hide used driver timed out'; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Preferences: hide a sketch when a feature uses it none' 'the preference set to None in Preferences › Sketch'
  ui_expect_log 'Preferences: hide a sketch when a feature uses it non_construction' 'the preference set to Non-construction features'
  ui_expect_log 'TestDriver: done' 'None: an extruded sketch stays shown; Non-construction features: an extruded one hides, one under a plane stays shown'
}

# In the Docked twin too: its pass starts from the preference that this one saves
# (Non-construction features, kept over a restart; mitcad#7777).
hide_used_round "Floating, from the default" 1 --chrome=floating
if ui_layout_part docked; then
  hide_used_round "Docked, after a restart" 2 --chrome=docked
fi
ui_finish 'UI sketch hide used'
