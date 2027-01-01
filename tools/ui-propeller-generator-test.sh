#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/PropellerCommand.cpp app/commands/BladeInputs.cpp app/commands/AirfoilInputs.cpp app/commands/PlaceInputs.cpp
# check-all sources: core/model/src/features/propeller.rs core/model/src/features/propeller core/model-api/src/propellers.rs
# check-all sources: tools/ui-scripts/propeller-generator.mitcad-ui
# Propeller (mitcad#7254) in the Floating and the Docked layout: its preview
# on XY with its directions and the highlighted station, canceled without a
# trace; a station inserted, a profile of its own, a named chord, the other
# rotation; edited with its values back, a bore wider than the hub refused in
# words, blade angles, four blades apart from the hub, Undo and Redo. The
# steps are tools/ui-scripts/propeller-generator.mitcad-ui.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-propeller-generator-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-propeller-generator.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50 MITCAD_TEST_INPUT=$here/ui-scripts/propeller-generator.mitcad-ui
ui_start_display

# propeller NAME [app arguments]: the script's steps in one layout.
propeller() {
  local name=$1
  shift
  echo "=== Propeller, $name"
  export MITCAD_TEST_WORK=$work/$name
  mkdir -p "$MITCAD_TEST_WORK"
  ui_start_app --ui=qt --no-mcp --no-recovery "$@"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the propeller driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { grep -E 'TestDriver|Propeller|propeller' "$UI_LOG" | tail -24 >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' \
    "$name: a propeller previewed, canceled, made with a station inserted, edited, undone and redone"
}

propeller "Floating" --chrome=floating
if ui_layout_part docked; then
  propeller "Docked" --chrome=docked
fi
ui_finish 'UI propeller generator'
