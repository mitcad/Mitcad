#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WoodJointCommands.cpp core/model-build/src/panel_joint.rs
# check-all sources: tools/cli/tests/build_panels.mitcad tools/cli
# check-all sources: app/framework/TestDriver.cpp tools/ui-wood-lib.sh
# check-all sources: tools/ui-scripts/wood-joint-panels.mitcad-ui tools/ui-scripts/wood-joint-panels.json
# Wood Joint between two Build panels (mitcad#2604, step 2) through the real
# UI, with the volumes the model reports: the input script
# tools/ui-scripts/wood-joint-panels.mitcad-ui (a dado from the standing
# sheet into the lying one, picked where their occurrences show them, and
# Undo) on the layout mitcad-cli makes from
# tools/ui-scripts/wood-joint-panels.json on the synthetic board and sheet
# of tools/cli/tests/build_panels.mitcad. The same script runs on Windows
# (app.ui-windows-wood-joint-panels) and macOS
# (app.ui-macos-wood-joint-panels).
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-wood-joint-panels-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-wood-lib.sh"
wood_ui_test wood-joint-panels "a dado between two Build panels, its volumes, undone in one step"
