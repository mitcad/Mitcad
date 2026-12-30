#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WoodJointCommands.cpp core/model/src/features/wood_joint.rs
# check-all sources: app/commands/MortiseTenonCommands.cpp app/framework/CommandSession.cpp tools/cli
# check-all sources: app/framework/TestDriver.cpp tools/ui-wood-lib.sh
# check-all sources: tools/ui-scripts/wood-joint.mitcad-ui tools/ui-scripts/wood-joint.json
# Wood Joint (mitcad#2604, the Build tab's Connect group) through the real
# UI, with the volumes the model reports: the input script
# tools/ui-scripts/wood-joint.mitcad-ui (it says what it does: a tongue and
# groove made and edited, a dowel, a sliding dovetail) on the boards
# mitcad-cli makes from tools/ui-scripts/wood-joint.json. The same script
# runs on Windows (app.ui-windows-wood-joint) and macOS
# (app.ui-macos-wood-joint).
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-wood-joint-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# Its one driver script reads no pixels (mitcad#7633); the library cannot tell,
# as ui-wood-lib.sh makes the script's name.
UI_VIEW_SAMPLES=${UI_VIEW_SAMPLES:-half}
. "$here/ui-test-lib.sh"
. "$here/ui-wood-lib.sh"
wood_ui_test wood-joint "a tongue and groove made and edited, a dowel and a sliding dovetail, with their volumes"
