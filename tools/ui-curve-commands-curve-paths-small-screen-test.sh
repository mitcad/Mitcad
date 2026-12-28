#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SweepCommands.cpp
# check-all sources: app/commands/CommandSupport.cpp app/framework/CommandSession.cpp app/framework/TestDriver.cpp
# check-all sources: geometry/src/sweep.cpp
# check-all sources: tools/ui-scripts/curve-commands-curve-paths.mitcad-ui tools/ui-scripts/curve-commands-curve-types.json
# check-all sources: tools/cli
# check-all sources: tools/ui-curve-commands-curve-paths-test.sh
# tools/ui-curve-commands-curve-paths-test.sh on the Windows build VM's
# screen, 1024 x 768 (mitcad#7618), where its Windows twin failed before
# 0.98.0 while it passed on the larger screen. Sweep's and Pipe's paths by a
# click: a circle 3 mm across is a few pixels wide there beside the
# command's card until the view is brought near it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-curve-commands-curve-paths-small-screen-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export UI_SCREEN_WIDTH=1024 UI_SCREEN_HEIGHT=768
exec bash "$here/ui-curve-commands-curve-paths-test.sh"
