#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserMaterialMenu.cpp app/browser/BrowserController.cpp
# check-all sources: app/browser/BrowserController.hpp app/print/MaterialTargets.cpp app/print/MaterialsDialog.cpp
# check-all sources: app/MainWindowSelectionCreate.cpp core/model-api/src/material_targets.rs tools/cli
# check-all sources: tools/ui-scripts/material-components.mitcad-ui tools/ui-scripts/material-components.json
# check-all sources: tools/ui-scripts/material-linked-source.json
# Material for several components on the selection card's Component row
# (mitcad#4398, follow-up of mitcad#4355) through the real UI
# (tools/ui-scripts/material-components.mitcad-ui): two local components,
# one body's appearance set by hand, then their bodies made of different
# materials: Material ▸ asks first, once for both, and Cancel changes
# nothing; Assign to All and Replace give both bodies in one undo step. A
# local component with a linked one under the Assembly policy: the menu
# says the linked one is set in its linked design, and a pick gives the
# local component's body alone, the linked one's bodies in this design
# unchanged.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-material-components-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-material-components.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/material-components.mitcad-ui

# design json file: a design written by mitcad-cli, its output shown on a
# failure.
design() {
  "$cli" run "$1" --save "$2" > "$work/cli.log" 2>&1 ||
    { cat "$work/cli.log"; ui_fail "mitcad-cli could not make $(basename "$2")"; exit 1; }
}
design "$here/ui-scripts/material-linked-source.json" "$work/bracket.mitcad"
# Made in the linked design's folder: the link is the file name.
(cd "$work" && design "$here/ui-scripts/material-components.json" "$work/components.mitcad") || exit 1

ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/components.mitcad"
for _ in $(seq 1 1200); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail 'several components material driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'Material for 2 components asks: Test glass (1 body), Test oak (1 body)' \
  'Material for two components of different materials asks once'
ui_expect_log 'Material for 2 components: set in the linked design: bracket' \
  'a linked component is left out, set in its linked design'
ui_expect_log 'TestDriver: quit' 'the questions, Cancel, Assign to All, and a linked component left out'
ui_finish 'UI Material for several components'
