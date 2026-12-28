#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SurfaceCommands.cpp app/commands/SweepCommands.cpp app/commands/LoftPanelExtras.cpp
# check-all sources: app/commands/LoftEdit.cpp app/framework/Selection.cpp app/MainWindowSheet.cpp
# check-all sources: geometry/src/loft.cpp geometry/src/loft_skin.cpp geometry/src/skin.cpp
# check-all sources: core/model/src/features/loft.rs core/model/src/recompute.rs tools/cli
# check-all sources: tools/ui-scripts/loft-matching.mitcad-ui tools/ui-scripts/loft-matching.json
# check-all sources: tools/ui-loft-matching-test.sh
# check-all sources: app/framework/TestDriver.cpp
# Loft's matching points and section sketches
# (tools/ui-loft-matching-test.sh) on the Windows build VM's screen,
# 1024 x 768 (mitcad#6351), in the Docked and the Floating layout: the
# circles picked for the new surface loft lie beside the panel in the small
# view. The Docked pass plays the new surface loft only: Loft1's edits aim
# at nothing in the view, and ui-loft-matching has them in that layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-loft-matching-small-screen-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export UI_SCREEN_WIDTH=1024 UI_SCREEN_HEIGHT=768
status=0
echo '=== The Docked layout on a screen of 1024 x 768'
UI_LAYOUT_PASS=docked UI_LOFT_NEW_ONLY=1 bash "$here/ui-loft-matching-test.sh" || status=1
echo '=== The Floating layout on a screen of 1024 x 768'
UI_CHROME=floating bash "$here/ui-loft-matching-test.sh" || status=1
exit $status
