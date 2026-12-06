#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MoveCommands.cpp app/commands/MoveTarget.cpp app/commands/MoveTarget.hpp
# check-all sources: app/files/MainWindowFiles.cpp app/framework/TestDriver.cpp app/framework/TestDriverOrbitCenter.cpp
# check-all sources: core/model/src/features/moves.rs core/model/src/features/point_pattern.rs tools/cli
# check-all sources: tools/ui-scripts/move-imported-p2p.mitcad-ui tools/ui-scripts/move-imported-p2p.json
# check-all sources: app/OcctViewer.cpp app/view/PickSpread.hpp app/PickContext.cpp
# Move/Copy Point to Point of an imported plate against a body of another
# component (mitcad#3409, GitHub #1144), through the real UI: the input
# script tools/ui-scripts/move-imported-p2p.mitcad-ui on the design
# mitcad-cli makes from tools/ui-scripts/move-imported-p2p.json, with the
# .f3d test_exchange writes imported into it. The plate's occurrence moves
# from a vertex of the plate onto a vertex of a component placed twice,
# with the plate's parent active and with a component of another branch
# active, in the preview as on OK; its edit shows the two picks; the
# plate's body moves within its component with that component active;
# undo puts each back.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-move-imported-p2p-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
build=$(cd "$(dirname "$UI_APP")/.." && pwd)
cli=${UI_CLI:-$build/tools/cli/mitcad-cli}
test_exchange=${UI_TEST_EXCHANGE:-$build/core/test_exchange}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-move-imported-p2p.XXXXXX") || exit 1
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/move-imported-p2p.json" --save "$work/host.mitcad" > "$work/setup.log" 2>&1 &&
  "$test_exchange" --write-f3d "$work/imported.f3d" >> "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/move-imported-p2p.mitcad-ui
export MITCAD_TEST_STEP_MS=100
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/host.mitcad"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && ui_fail 'Move/Copy Point to Point driver timed out'
wait "$UI_RUNNER" || ui_fail 'Move/Copy Point to Point driver failed'
UI_RUNNER=""
ui_expect_log 'Moved 1 components (Point to Point)' 'the imported plate moved onto the other component'
ui_expect_log 'Move/Copy: moving in C4 (at O5), the parent of O5/O6 (active component C3)' \
  "the plate in another branch moved in its parent"
ui_expect_log 'Moved 1 bodies (Point to Point)' "the plate's body moved within its component"
ui_expect_log 'TestDriver: done' 'Point to Point across components after an import'
ui_finish 'UI Move/Copy Point to Point of an imported plate'
