#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-fillet-handle-test.sh
# check-all sources: app/commands/ChamferHandles.cpp app/commands/ChamferHandles.hpp app/commands/FilletCommands.cpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/CommandSession.cpp app/framework/RememberedValues.cpp
# check-all sources: tools/cli app/framework/LengthUnits.cpp
# The Docked pass of tools/ui-fillet-handle-test.sh, a test of its
# own twice a day (mitcad#6063, tools/test-categories.tsv): that script with
# the app in the Docked layout:
# Fillet's Radius and Chamfer's Equal Distance on the inside corner.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-fillet-handle-docked-test.sh
UI_LAYOUT_PASS=docked
# shellcheck source=tools/ui-fillet-handle-test.sh
source "$(dirname "$0")/ui-fillet-handle-test.sh"
