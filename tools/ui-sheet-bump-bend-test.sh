#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp app/commands/CommandSupport.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/sheet core/model-leaves/src/sheet core/model/src/features/sheet_bump.rs tools/cli
# check-all sources: tools/ui-scripts/sheet-bump-bend.mitcad-ui tools/ui-scripts/sheet-bump-bend.json
# Bump Bending's panel (mitcad#6029, follow-up of mitcad#5823) through the
# real UI in the Floating and the Docked layout: the input script
# tools/ui-scripts/sheet-bump-bend.mitcad-ui on a design that mitcad-cli
# makes (tools/ui-scripts/sheet-bump-bend.json: a flange's 40 mm bend and,
# apart from it, a sketched section). Both sources (the flange's bend and the
# section), Automatic and Manual, Compare Sections on and off, OK, then Edit
# Feature of each with the Number of Bends changed; the replaced bend is
# loaded back when the feature is edited.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-bump-bend-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-bump-bend.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-bump-bend.mitcad-ui
# A window high enough that the panel's inputs need little scrolling.
UI_SCREEN_HEIGHT=1100
ui_start_display

# bump NAME [app arguments]: the script's steps in one layout, on a new copy
# of the design in a folder of its own.
bump() {
  local name=$1
  shift
  echo "=== Bump Bending, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  "$cli" run "$here/ui-scripts/sheet-bump-bend.json" --save "$files/sheet-bump-bend.mitcad" || exit 1
  ui_start_app --ui=qt --no-mcp "$@" --open "$files/sheet-bump-bend.mitcad"
  for _ in $(seq 1 1500); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the Bump Bending driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'Added Bump Bending as F6' "$name: the flange's bend replaced by bump bends"
  ui_expect_log 'Editing F6 with Bump Bending' "$name: the bump bending edited, its bend loaded back"
  ui_expect_log 'Edited F6' "$name: Manual's Number of Bends changed"
  ui_expect_log 'Added Bump Bending as F7' "$name: a sketched section made of bump bends"
  ui_expect_log 'Edited F7' "$name: the section's bump bending edited"
  ui_expect_log 'TestDriver: done' "$name: Bump Bending through the panel"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  bump "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  bump "Docked" --chrome=docked
fi
ui_finish 'UI sheet bump bending'
