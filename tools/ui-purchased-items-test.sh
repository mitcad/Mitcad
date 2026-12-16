#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/build/PurchasedItems.cpp app/build/PurchasedItemDialog.cpp app/build/BuildLists.cpp
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: core/model/src/document/purchased_items.rs core/model-api/src/purchased_items.rs
# check-all sources: tools/ui-scripts/purchased-items.mitcad-ui tools/ui-scripts/purchased-items.json tools/cli
# A design's purchased items in the application (mitcad#5005) through the
# real UI, by the steps of tools/ui-scripts/purchased-items.mitcad-ui, on a
# design that mitcad-cli makes (tools/ui-scripts/purchased-items.json: Base,
# Rail placed twice, a drawing with a Bill of Materials table):
#   - Add Purchased Item… adds "Grease EP2, 400 g cartridge" with quantity 1
#     and part number GR-400 as one undo step, after refusing a quantity
#     with a unit in the dialog's words;
#   - the Browser's Purchased Items folder, the root's last row;
#   - the Bill of Materials window lists it last with its part number, its
#     quantity is typed in place, and the drawing's table shows it;
#   - Undo, Edit Purchased Item… from the Browser row, and Remove Purchased
#     Item from the window's row menu.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-purchased-items-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-purchased-items.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/purchased-items.mitcad-ui
"$cli" run "$here/ui-scripts/purchased-items.json" --save "$work/purchased-items.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$work/purchased-items.mitcad"
for _ in $(seq 1 900); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'purchased items driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
if grep -Eq '^TestDriver: FAIL([[:space:]]|$)' "$UI_LOG"; then
  grep -E '^TestDriver: FAIL' "$UI_LOG"
  ui_fail 'a step failed'
fi
ui_expect_log 'Purchased item added: Grease EP2, 400 g cartridge: ' 'Add Purchased Item… adds the item'
ui_expect_log 'Browser purchased items: (last row of the root); Grease EP2, 400 g cartridge' \
  'the Browser folder, the root'"'"'s last row'
ui_expect_log 'Build BOM purchased item set: Grease EP2, 400 g cartridge Quantity: 3' \
  'the quantity typed in the Bill of Materials'
ui_expect_log 'Purchased item edited: Grease EP2, 400 g cartridge: supplier Lube Co' \
  'Edit Purchased Item… from the Browser row'
ui_expect_log 'Build BOM purchased item removed: Grease EP2, 400 g cartridge' 'Remove Purchased Item'
ui_expect_log 'TestDriver: done' 'every step of the purchased items passed'
ui_finish 'UI purchased items'
