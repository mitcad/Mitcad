#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/ImportHistoryChoice.cpp app/files/ImportHistoryChoice.hpp app/files/F3dImport.cpp
# check-all sources: app/files/MainWindowFiles.cpp app/files/FileDialogs.cpp core/import-replay/src/preserve.rs
# check-all sources: core/ffi-imports/src/f3d_import.rs core/ffi-kernel/src/kernel/exchange.rs
# Preserve parametric history in File > Open (mitcad#7372): Import Design
# asks what becomes of the features that do not rebuild.
#   - A synthetic design (test_exchange --write-f3d-deviation): a cube whose
#     timeline (MITCAD_TEST_IMPORT_DUMP) rounds an edge with a radius of
#     50 mm, which cannot build.
#   - Escape at Import Design: nothing is imported.
#   - Preserve parametric history (Alt+P): the import report counts the
#     rounding as failed, with an error on its row, and the Timeline shows it
#     as failed.
#   - A double-click on it (Edit Feature), the radius set to 2 mm, OK: it
#     builds. Undo: it fails again.
#
# Runs headless on Xvfb (see ui-test-lib.sh); Qt's own file dialogs
# (--no-native-dialogs), so that paths can be typed.
# Usage: tools/ui-preserve-history-test.sh

source "$(dirname "$0")/ui-test-lib.sh"
# Open replaces the design, as these steps expect (mitcad#1172).
ui_open_in_current_window

TEST_EXCHANGE=${UI_TEST_EXCHANGE:-$(cd "$(dirname "$UI_APP")/.." && pwd)/core/test_exchange}
WORK=$(mktemp -d "${TMPDIR:-/tmp}/mitcad-ui-preserve-history.XXXXXX")
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

"$TEST_EXCHANGE" --write-f3d-deviation "$WORK" > "$WORK/write.log" 2>&1 || { cat "$WORK/write.log"; ui_fail "no .f3d file"; }
PART="$WORK/Rounding.f3d"
NAME=$(basename "$PART")
# The rounding's radius: 50 mm (5 cm) in place of 2 mm.
sed -i 's/"expression": "2 mm"/"expression": "50 mm"/; s/"value": 0\.2\b/"value": 5.0/' "$WORK/Rounding.dump.json"
[ "$(grep -c '"50 mm"' "$WORK/Rounding.dump.json")" = 2 ] || ui_fail "the test design's radius is not where it was"

# open_design: File > Open of the design, Import Design shown.
open_design() {
  ui_key ctrl+o
  ui_type_path 'Open' "$PART"
  ui_focus_dialog '^Import Design$'
}

ui_start_display
for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  echo "=== $layout"
  export MITCAD_TEST_IMPORT_DUMP="$WORK/Rounding.dump.json"
  ui_start_app --chrome="$layout" --no-native-dialogs
  unset MITCAD_TEST_IMPORT_DUMP

  echo "--- canceled"
  ui_mark
  ui_step "open the design (Ctrl+O)"        open_design
  ui_step "cancel (Escape)"                 ui_key Escape
  ui_expect_new "Import Design: $NAME: canceled" "Import Design is canceled"
  ui_focus_main
  ui_sync
  ui_expect_none "Import of $NAME started" "nothing is imported"

  echo "--- the history preserved"
  ui_mark
  ui_step "open the design (Ctrl+O)"        open_design
  ui_step "Preserve parametric history (Alt+P)" ui_key alt+p
  ui_step "import (Enter)"                  ui_key Return
  ui_expect_new "Import Design: $NAME: Preserve parametric history" "the choice is taken"
  ui_expect_new "Import report: $NAME: 3 items (2 parametric, 0 partial, 0 fallback, 0 skipped, 1 failed)" \
    "the rounding is kept, failing" 60
  ui_expect_new "Import report row: $NAME: 2 Fillet1: error" "its row says so"
  ui_focus_dialog '^Import Report$'
  ui_step "close the report (Enter)"        ui_key Return
  ui_expect_new "Timeline cell Fillet1: failed" "the Timeline shows it as failed"

  echo "--- repaired"
  ui_focus_main
  ui_wait_idle
  ui_mark
  ui_step "edit Fillet1 (double-click)"     ui_double_click_logged "Timeline Fillet1"
  ui_expect_new " with Fillet" "Edit Feature opens on it"
  ui_expect_new "Panel Fillet input sets.0.radius at" "its radius is shown"
  ui_wait_idle
  ui_mark
  ui_step "radius 2"                        ui_type_in "Panel Fillet input sets.0.radius" "2"
  ui_expect_new "Preview Fillet: ok" "it builds"
  ui_wait_idle
  ui_step "OK (Enter)"                      ui_key Return
  ui_expect_new "Edited F" "the rounding is repaired"
  ui_focus_main
  ui_wait_idle
  ui_mark
  ui_step "undo (Ctrl+Z)"                   ui_key ctrl+z
  ui_expect_new "Undo: Edit Fillet1" "the repair is one undo step"
  ui_expect_new "Timeline cell Fillet1: failed" "it fails again"
  ui_stop_app
done

ui_finish "preserve parametric history"
