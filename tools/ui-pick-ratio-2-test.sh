#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-pick-test.sh tools/ui-image-stats.py
# check-all sources: app/PickContext.cpp app/PickContext.hpp app/OcctViewer.cpp app/OcctViewer.hpp app/view
# check-all sources: tools/cli app/framework app/commands/FilletCommands.cpp
# Picking edges next to faces (mitcad#29) at device pixel ratio 2: the clicks
# 4 logical pixels off the inside edge and one outside edge, whose pick width
# is in device pixels. A part of tools/ui-pick-test.sh, a test of its own
# (mitcad#6239).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pick-ratio-2-test.sh
UI_PICK_PART=ratio-2
# shellcheck source=tools/ui-pick-test.sh
source "$(dirname "$0")/ui-pick-test.sh"
