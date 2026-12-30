#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# Folding (mitcad#6759): a sheet part between its flat pattern and its
# finished shape. The slider dragged, a fold stepped to, played and paused,
# the collision of its lips found, all folds at once, and the panel closed
# with the design as it was (tools/ui-scripts/sheet-folding.mitcad-ui).
# check-all sources: app/sheet/FoldingDock.cpp app/sheet/FoldingStage.cpp app/sheet/MainWindowFolding.cpp
# check-all sources: app/view/SheetStageOverlay.cpp core/model/src/sheet/folding.rs
# check-all sources: core/model/src/sheet/folding/mesh.rs core/model/src/sheet/folding/collision.rs
# check-all sources: core/model-api/src/sheet_folding.rs
# check-all sources: tools/ui-scripts/sheet-folding.mitcad-ui tools/ui-scripts/sheet-folding.json
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-sheet-folding.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=50
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-folding.mitcad-ui
design=$work/channel.mitcad
"$cli" run "$here/ui-scripts/sheet-folding.json" --save "$design" || exit 1
ui_start_display
ui_start_app --ui=qt --no-native-dialogs --no-mcp --open "$design"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Folding timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'Folding drags, steps, plays, finds the collision and leaves the design as it was'
ui_finish 'UI Folding of a sheet part'
