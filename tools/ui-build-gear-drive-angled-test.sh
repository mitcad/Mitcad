#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/BuildGearDriveCommand.cpp app/commands/BuildCommands.cpp app/commands/PlaceInputs.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/TestDriver.cpp app/MainWindow.cpp
# check-all sources: core/model-api/src/gear_drives.rs core/model/src/features/gear.rs core/model/src/motion_links.rs
# check-all sources: core/model/src/joints.rs tools/cli tools/ui-scripts/build-gear-drive.json tools/ui-build-gear-drive-test.sh
# check-all sources: tools/ui-scripts/build-gear-drive-bevel.mitcad-ui
# check-all sources: tools/ui-scripts/build-gear-drive-worm.mitcad-ui tools/ui-scripts/build-gear-drive-crown.mitcad-ui
# The gear drives of crossing axes (mitcad#2608, mitcad#2827, mitcad#2932):
# tools/ui-build-gear-drive-test.sh run with GEAR_DRIVES="bevel worm crown",
# so that neither test is over the time of one UI test. Change the script,
# not this file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-gear-drive-angled-test.sh

GEAR_DRIVES="bevel worm crown"
# shellcheck source=tools/ui-build-gear-drive-test.sh
source "$(dirname "$0")/ui-build-gear-drive-test.sh"
