#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/DerivedPartCommands.cpp app/OcctViewer.cpp app/view/TexturedBody.hpp
# check-all sources: app/render/GrainProjection.hpp app/framework/Appearances.cpp app/MainWindow.cpp
# check-all sources: core/model/src/build/part_info.rs core/model-base/src/appearance/grain.rs
# check-all sources: tools/cli/tests/build_panels.mitcad tools/cli
# check-all sources: app/framework/TestDriver.cpp tools/ui-wood-lib.sh
# check-all sources: tools/ui-scripts/panel-grain-view.mitcad-ui tools/ui-scripts/panel-grain-view.json
# A Build panel's grain in the view, turned (mitcad#2604, step 4;
# mitcad#3737) through the real UI: the input script
# tools/ui-scripts/panel-grain-view.mitcad-ui (the sheet drawn with the
# plywood's texture, none of its own grain while it runs along the longer
# side; Along the Width, then turned Along the Height: the view lays the
# texture along the sheet's x, then its y) on a joist and a plywood sheet
# mitcad-cli places from tools/ui-scripts/panel-grain-view.json on the
# synthetic board and sheet of tools/cli/tests/build_panels.mitcad. The same
# script runs on Windows (app.ui-windows-panel-grain-view) and macOS
# (app.ui-macos-panel-grain-view).
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-panel-grain-view-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-wood-lib.sh"
wood_ui_test panel-grain-view "the sheet's grain in the view, along its width and turned along its height"
