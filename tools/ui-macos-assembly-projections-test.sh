#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SketchCommands.cpp app/files/MainWindowEditInPlace.cpp app/MainWindow.cpp
# check-all sources: app/MainWindowContextMenu.cpp app/sketch/SketchController.cpp tools/cli
# check-all sources: tools/ui-scripts/assembly-projections.mitcad-ui tools/ui-scripts/edit-in-place-part.json
# check-all sources: tools/ui-scripts/edit-in-place-holder.json
# Assembly projections in the UI (mitcad#3557) on macOS, through the test
# driver, as tools/ui-assembly-projections-test.sh on Linux: the shared
# steps tools/ui-scripts/assembly-projections.mitcad-ui in the Floating and
# the Docked layout. A part edited in place projects the plate of its
# assembly with Link to Assembly (hidden until a pick of the assembly);
# Freeze Projection in the SKETCH tab's MODIFY menu and, with Update
# Assembly Projections, in the projected line's context menu; Update
# Assembly Projections from the command search; Freeze Projection and its
# Undo.
# Exit status: 0 passed, 1 failed, 2 wrong usage, 77 skipped (no window
# server).
# Usage: tools/ui-macos-assembly-projections-test.sh <app> <mitcad-cli> [output directory]
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" -lt 2 ] || [ "$#" -gt 3 ]; then
  echo "usage: $0 <app> <mitcad-cli> [output directory]" >&2
  exit 2
fi
ui_init "$1" "${3:-ui-macos-assembly-projections}"
UI_TIMEOUT=300
cli=$(cd "$(dirname "$2")" && pwd)/$(basename "$2")

# run <chrome>: the shared steps on fresh fixtures in a folder of their own,
# the app started on the holder in that layout.
run() {
  local name=$1
  local work=$UI_OUT/files-$1
  echo "--- $name"
  mkdir -p "$work"
  "$cli" run "$here/ui-scripts/edit-in-place-part.json" --save "$work/part.mitcad" > "$UI_OUT/setup.log" 2>&1 || {
    cat "$UI_OUT/setup.log" >&2
    ui_fail "mitcad-cli: the part ($name)"
    return
  }
  # The holder made in the part's folder: the link is part.mitcad.
  (cd "$work" && "$cli" run "$here/ui-scripts/edit-in-place-holder.json" --save "$work/holder.mitcad") \
    > "$UI_OUT/setup.log" 2>&1 || {
    cat "$UI_OUT/setup.log" >&2
    ui_fail "mitcad-cli: the holder ($name)"
    return
  }
  MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100 MITCAD_TEST_INPUT=$here/ui-scripts/assembly-projections.mitcad-ui \
    MITCAD_TEST_RUN=$1 \
    ui_run_app "assembly-projections-$1" --ui=qt --no-recovery --no-mcp --no-native-dialogs --chrome="$1" \
    --open "$work/holder.mitcad"
  ui_expect_no_log '^TestDriver: FAIL' "no failed driver assertion ($name)"
  ui_expect_log '^Project with Options…: Link to Assembly = on$' "Link to Assembly shown and checked ($name)"
  ui_expect_log '^Update Assembly Projections from holder[.]mitcad: 0 sketches updated$' \
    "Update Assembly Projections from the command search ($name)"
  ui_expect_log '^Froze projected geometry: ' "Freeze Projection from the context menu ($name)"
  ui_expect_log '^TestDriver: quit' "the menus, the update, Freeze Projection and Undo ($name)"
}

run floating
run docked
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: UI macOS Assembly projections'
