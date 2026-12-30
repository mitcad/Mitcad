#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/CaseworkCommand.cpp core/model-api/src/casework.rs
# check-all sources: core/model-api/src/casework/hardware.rs core/model/src/document/library_parts.rs
# check-all sources: core/vcs/src/library tools/cli app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: tools/ui-wood-lib.sh tools/ui-scripts/casework-hardware.mitcad-ui tools/ui-scripts/casework.json
# check-all sources: tools/ui-scripts/casework-hardware-hinge.json tools/ui-scripts/casework-hardware-slide.json
# Casework's Hinges and Drawer Slides (mitcad#2604, step 3; mitcad#3737)
# through the real UI: the input script
# tools/ui-scripts/casework-hardware.mitcad-ui (it says what it does: a
# cabinet with two doors gets four hinges from the library by the hinge's
# mount frame, the first where its door's back takes it; a drawer gets its
# pair of slides) on an empty design, with a component library of a
# synthetic cup hinge and drawer slide that tools/ui-wood-lib.sh makes with
# mitcad-cli (no supplier's files) and fetches from a local git repository.
# The same script runs on Windows and macOS. Runs headless on Xvfb (see
# ui-test-lib.sh).
# Usage: tools/ui-casework-hardware-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# Its one driver script reads no pixels (mitcad#7633); the library cannot tell,
# as ui-wood-lib.sh makes the script's name.
UI_VIEW_SAMPLES=${UI_VIEW_SAMPLES:-half}
. "$here/ui-test-lib.sh"
. "$here/ui-wood-lib.sh"
wood_ui_test casework-hardware "a cabinet's hinges and a drawer's slides placed from the library by their mount frames"
