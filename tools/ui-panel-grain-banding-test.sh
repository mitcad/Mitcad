#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/DerivedPartCommands.cpp app/build/BuildLists.cpp
# check-all sources: core/model-build/src/place.rs core/model-build/src/wood_list.rs core/model-api/src/build.rs
# check-all sources: tools/cli/tests/build_panels.mitcad tools/cli
# check-all sources: app/framework/TestDriver.cpp tools/ui-wood-lib.sh
# check-all sources: tools/ui-scripts/panel-grain-banding.mitcad-ui tools/ui-scripts/panel-grain-banding.json
# A Build panel's Grain and Edge Banding in its own panel (mitcad#2604,
# steps 4 and 5) through the real UI: the input script
# tools/ui-scripts/panel-grain-banding.mitcad-ui (the sheet's Derived
# Component with Grain and Edge Banding, Along the Height with one edge
# banded 2 mm in one undo step, the Cut List's Panels row, Undo) on a joist
# and a sheet mitcad-cli places from tools/ui-scripts/panel-grain-banding.json
# on the synthetic board and sheet of tools/cli/tests/build_panels.mitcad.
# The same script runs on Windows and macOS. Runs headless on Xvfb (see
# ui-test-lib.sh).
# Usage: tools/ui-panel-grain-banding-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# Its one driver script reads no pixels (mitcad#7633); the library cannot tell,
# as ui-wood-lib.sh makes the script's name.
UI_VIEW_SAMPLES=${UI_VIEW_SAMPLES:-half}
. "$here/ui-test-lib.sh"
. "$here/ui-wood-lib.sh"
wood_ui_test panel-grain-banding "the sheet's grain and edge banding set, listed and undone"
