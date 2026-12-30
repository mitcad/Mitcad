#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/build/BuildLists.cpp core/model-api/src/casework/shop.rs
# check-all sources: core/model-build/src/panel_joint.rs core/model-build/src/wood_list.rs
# check-all sources: tools/cli/tests/build_panels.mitcad tools/cli
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/ui-wood-lib.sh
# check-all sources: tools/ui-scripts/wood-shop-drawings.mitcad-ui tools/ui-scripts/wood-shop-drawings.json
# Shop drawings of the wooden parts from the Cut List (mitcad#2604, step 5;
# mitcad#3737) through the real UI: the input script
# tools/ui-scripts/wood-shop-drawings.mitcad-ui (Shop Drawings under the Cut
# List's Panels table makes a drawing with a sheet per part in one undo
# step; the notes give the panels' sizes as cut, their grain and the dado
# that joins them) on two Build panels joined by a dado that mitcad-cli
# places from tools/ui-scripts/wood-shop-drawings.json on the synthetic
# board and sheet of tools/cli/tests/build_panels.mitcad. The same script
# runs on Windows and macOS. Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-wood-shop-drawings-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# Its one driver script reads no pixels (mitcad#7633); the library cannot tell,
# as ui-wood-lib.sh makes the script's name.
UI_VIEW_SAMPLES=${UI_VIEW_SAMPLES:-half}
. "$here/ui-test-lib.sh"
. "$here/ui-wood-lib.sh"
wood_ui_test wood-shop-drawings "a drawing with a sheet per part made from the Cut List, the panels' joint in its notes"
