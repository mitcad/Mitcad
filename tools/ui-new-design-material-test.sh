#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/NewDesignMaterial.cpp app/view/NewDesignMaterialBox.cpp app/view/ViewController.cpp
# check-all sources: app/view/PreferencesRestore.cpp app/view/PreferencePages.cpp app/print/MaterialsDialog.cpp
# check-all sources: app/print/PrintLibrary.cpp app/MainWindowStart.cpp app/files/MainWindowAutosave.cpp app/main.cpp
# check-all sources: app/framework/CommandPanel.cpp
# check-all sources: app/framework/DocumentSession.cpp app/framework/AppSettings.cpp app/framework/TestDriver.cpp
# check-all sources: core/model/src/document/start_material.rs core/model/src/document/materials.rs
# check-all sources: tools/ui-scripts/new-design-material.mitcad-ui tools/ui-scripts/new-design-material-lost.mitcad-ui
# The default material for new designs (mitcad#6570) through the real UI:
# My library in the test's own folder has Shop PLA (orange) and Shop PETG.
#   1. tools/ui-scripts/new-design-material.mitcad-ui: Preferences › Design ›
#      Default material set to Shop PLA, New Design, a body that is made of
#      it and shows its orange, Use for New Designs in the Materials
#      manager, and Restore Defaults.
#   2. tools/ui-scripts/new-design-material-lost.mitcad-ui, a second start
#      with the preference left on Shop PLA: the untitled design at the start
#      has it; its file deleted, the next new design is Steel, with the
#      message, and Preferences shows Steel.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-new-design-material-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-new-design-material.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=60
# What takes the focus, should the picker close by itself.
export MITCAD_LOG_X_FOCUS=1
# My library in the test's own folder: no materials of the user's.
export MITCAD_PRINT_LIBRARY_DIR=$work/print-library
mkdir -p "$MITCAD_PRINT_LIBRARY_DIR/materials"

# item id name appearance color: a filament with its own appearance.
item() {
  printf '{"format": "mitcad-print-item", "version": 1,
 "material": {"id": "%s", "name": "%s", "density": 1.25, "appearance": "%s", "filament": {"filament_type": "PLA"}},
 "appearance": {"id": "%s", "name": "%s", "base_color": %s}}\n' "$1" "$2" "$3" "$3" "$3" "$4" \
    > "$MITCAD_PRINT_LIBRARY_DIR/materials/$1.json"
}
item shop-pla 'Shop PLA' shop_orange '[1.0, 0.4, 0.0]'
item shop-petg 'Shop PETG' shop_blue '[0.0, 0.2, 1.0]'

# run_script name description: one start of MitCad with that driver script,
# which ends it.
run_script() {
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  UI_MARK=0 # a new log
  ui_start_app --ui=qt --no-mcp --no-native-dialogs --chrome=floating
  # ui_start_app gives the main window the keyboard while the driver runs
  # already; under Preferences that takes the activation from the Default
  # Material picker, which closes. The script waits for this file first.
  : > "$work/$1.started"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$2: the driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; ui_fail "$2: the driver failed"; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$2"
}

# New replaces the untouched untitled design (no second window to follow).
ui_open_in_current_window
ui_start_display
run_script new-design-material 'the preference, New Design, Use for New Designs and Restore Defaults'
run_script new-design-material-lost 'the start with the preference, and a deleted material'
ui_finish 'UI default material for new designs'
