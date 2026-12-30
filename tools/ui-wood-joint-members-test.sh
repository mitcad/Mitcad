#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/WoodJointCommands.cpp app/commands/MortiseTenonCommands.cpp
# check-all sources: app/commands/CommandSupport.cpp core/model/src/features/wood_joint.rs
# check-all sources: core/model/src/features/mortise_tenon tools/cli
# check-all sources: app/framework/TestDriver.cpp tools/ui-wood-lib.sh
# check-all sources: tools/ui-scripts/wood-joint-members.mitcad-ui tools/ui-scripts/wood-joint-members.json
# Wood Joint between timber members placed as sibling components, as Build
# places them (mitcad#2825), through the real UI, with the volumes the model
# reports: the input script tools/ui-scripts/wood-joint-members.mitcad-ui
# (a dado from the rail's end into the post, each picked where its
# occurrence shows it, edited, and undone one step at a time) on the
# members mitcad-cli makes from tools/ui-scripts/wood-joint-members.json.
# The same script runs on Windows and macOS. Runs headless on Xvfb (see
# ui-test-lib.sh).
# Usage: tools/ui-wood-joint-members-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# Its one driver script reads no pixels (mitcad#7633); the library cannot tell,
# as ui-wood-lib.sh makes the script's name.
UI_VIEW_SAMPLES=${UI_VIEW_SAMPLES:-half}
. "$here/ui-test-lib.sh"
. "$here/ui-wood-lib.sh"
wood_ui_test wood-joint-members "a dado between members of two components, edited and undone"
