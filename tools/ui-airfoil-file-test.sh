#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/AirfoilInputs.cpp app/commands/SketchAirfoilCommands.cpp app/commands/WingCommand.cpp
# check-all sources: core/sketch/src/airfoil/file_section.rs core/sketch/src/airfoil/file_fit.rs core/model-api/src/airfoil_profile.rs
# check-all sources: tools/ui-scripts/airfoil-file.mitcad-ui tools/ui-fixtures/airfoil-file
# Airfoils from files (mitcad#6186) in the Floating and the Docked layout:
# a sketch's airfoil given a file's section by a double-click, its chord
# still a parameter; a wing with a file at its root, typed and chosen in the
# file dialog, and a generated tip; a crossing and an absent file refused,
# another file in its place, Undo. The shared steps are
# tools/ui-scripts/airfoil-file.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-airfoil-file-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-airfoil-file.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50 MITCAD_TEST_INPUT=$here/ui-scripts/airfoil-file.mitcad-ui
ui_start_display

# files NAME [app arguments]: the script's steps in one layout.
files() {
  local name=$1
  shift
  echo "=== Airfoils from files, $name"
  export MITCAD_TEST_WORK=$work/$name
  mkdir -p "$MITCAD_TEST_WORK"
  cp "$here"/ui-fixtures/airfoil-file/*.dat "$MITCAD_TEST_WORK/" || exit 1
  ui_start_app --ui=qt --no-mcp --no-recovery --no-native-dialogs "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the airfoil file driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { grep -E 'TestDriver|Airfoil|Wing' "$UI_LOG" | tail -24 >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$name: an airfoil and a wing of a file, edited, replaced and refused"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  files "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  files "Docked" --chrome=docked
fi
ui_finish 'UI airfoil file'
