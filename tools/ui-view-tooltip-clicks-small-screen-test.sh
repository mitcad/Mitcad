#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view/ViewToolTip.cpp app/view/ViewToolTip.hpp app/framework/TestDriverSketch.cpp
# check-all sources: app/view/MeasureReadoutOverlay.cpp app/view/CommentPinOverlay.cpp app/view/CenterOfMassView.cpp
# check-all sources: tools/ui-scripts/view-tooltip-clicks.mitcad-ui tools/ui-scripts/view-tooltip-clicks.json
# check-all sources: tools/ui-view-tooltip-clicks-test.sh
# One click on the geometry under each tooltip of the 3D view
# (tools/ui-view-tooltip-clicks-test.sh, mitcad#4105) on the Windows build
# VM's screen, 1024 x 768, in the default layout, as
# tools/ui-windows-view-tooltip-clicks-test.ps1 runs it: in the small view
# too each tip lies over the geometry the click then picks.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-view-tooltip-clicks-small-screen-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export UI_SCREEN_WIDTH=1024 UI_SCREEN_HEIGHT=768
exec bash "$here/ui-view-tooltip-clicks-test.sh"
