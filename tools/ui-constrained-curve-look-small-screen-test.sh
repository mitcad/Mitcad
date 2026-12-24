#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ConstrainedCurveLook.cpp
# check-all sources: app/view/ConstrainedCurveLook.hpp app/view/ViewController.cpp app/MainWindow.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/constrained-curve-look.mitcad-ui tools/ui-scripts/sketch-halo-face.json
# check-all sources: tools/ui-constrained-curve-look-test.sh
# The fully constrained curves' custom style
# (tools/ui-constrained-curve-look-test.sh) as
# tools/ui-windows-constrained-curve-look-test.ps1 runs it at device pixel
# ratio 1.25 on the Windows build VM's screen (mitcad#6349): 1024 x 768
# device pixels, 819 x 614 logical ones, where Preferences is larger than
# the screen. The Line width box is brought onto the screen before its list
# opens: from below the screen's edge the list opens off the screen, where
# no pointer reaches it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-constrained-curve-look-small-screen-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# The screen in device pixels (UI_SCALE stays 1), the ratio Qt's.
export UI_SCALE=1 QT_SCALE_FACTOR=1.25 UI_SCREEN_WIDTH=1024 UI_SCREEN_HEIGHT=768
unset MITCAD_USER_QT_SCALE_FACTOR
exec bash "$here/ui-constrained-curve-look-test.sh"
