#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/CaseworkCommand.cpp core/model-api/src/casework.rs
# check-all sources: core/model/src/features/wood_joint.rs app/framework/CommandSession.cpp tools/cli
# check-all sources: app/framework/TestDriver.cpp tools/ui-wood-lib.sh
# check-all sources: tools/ui-scripts/casework.mitcad-ui tools/ui-scripts/casework.json
# Casework (mitcad#2604, step 3; the Build tab's Profile group) through the
# real UI, with the volumes the model reports: the input script
# tools/ui-scripts/casework.mitcad-ui (a box with rabbeted corners, its
# bottom in a groove and a sliding lid; a cabinet with a shelf in dados and
# a back in rabbets) on an empty design mitcad-cli makes. The same script
# runs on Windows and macOS. Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-casework-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# Its one driver script reads no pixels (mitcad#7633); the library cannot tell,
# as ui-wood-lib.sh makes the script's name.
UI_VIEW_SAMPLES=${UI_VIEW_SAMPLES:-half}
. "$here/ui-test-lib.sh"
. "$here/ui-wood-lib.sh"
wood_ui_test casework "a box and a cabinet made, their panels' volumes"
