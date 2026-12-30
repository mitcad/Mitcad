#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/print app/browser/BrowserMaterialMenu.cpp app/framework/TestDriver.cpp tools/cli app/browser/AppearanceDialog.cpp app/commands/MaterialCommands.cpp
# check-all sources: core/model-leaves/src/material.rs core/model/src/document/materials.rs core/model/src/document/print_settings.rs
# check-all sources: core/model-base/src/material_class.rs core/model-base/src/appearance.rs
# A filament's colour is its appearance (mitcad#1055), on a private Xvfb
# display: the test driver's script
# tools/ui-scripts/filament-appearance.mitcad-ui (shared with the Windows
# and macOS tests; it says what it does: Material ▸ PLA Basic ▸ an
# appearance for bodies and the root, a long material name shown in full in
# the Materials window's list, General's list of a material's appearances
# with Add… (the appearance library's popover, the material's class first,
# mitcad#1102), Make Default and Remove, a filament's Class fixed, the
# Appearances window grouped by class with the filament colours under FDM
# Plastic and the Appearance tool's picker on a PLA body, mitcad#1133)
# on a design mitcad-cli makes from
# tools/ui-scripts/filament-appearance.json, in the light color scheme
# (Qt's GTK platform theme, as tools/ui-theme-test.sh).
# Kept in the tests' cleanup, with its script and design:
# no other test tells what the appearances of a filament do in the UI.
# Usage: tools/ui-filament-appearance-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(dirname "$UI_APP")/../tools/cli/mitcad-cli}
ROOT=$(cd "$here/.." && pwd)
mkdir -p "$ROOT/build"
WORK=$(mktemp -d "${TMPDIR:-$ROOT/build}/ui-filament-appearance.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
"$CLI" run "$here/ui-scripts/filament-appearance.json" --save "$WORK/appearance.mitcad" > "$WORK/setup.log" 2>&1 || {
  cat "$WORK/setup.log" >&2
  exit 1
}
# The user's library in the test's own folder: no recent materials.
export MITCAD_PRINT_LIBRARY_DIR=$WORK/print-library
export QT_QPA_PLATFORMTHEME=gtk3
unset GTK_THEME
ui_start_display
MITCAD_TEST_COLOR_SCHEME=light MITCAD_TEST_INPUT=$here/ui-scripts/filament-appearance.mitcad-ui \
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --open "$WORK/appearance.mitcad"
for _ in $(seq 1 1500); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail "filament appearance driver timed out"; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "Material ▸ material ▸ appearance and the Materials window's appearances passed"
ui_finish "filament appearance"
