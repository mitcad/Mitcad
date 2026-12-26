#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/GearCommands.cpp core/model/src/features/gear.rs
# check-all sources: core/model-leaves/src/features/gear_profile/cycloid.rs core/model-leaves/src/features/gear_profile/worm.rs
# check-all sources: core/model-leaves/src/features/gear_profile/crown.rs core/model-leaves/src/features/gear_profile/lantern.rs
# check-all sources: core/model-leaves/src/features/gear_profile/hypocycloid.rs core/model-leaves/src/features/gear_profile/spherical.rs
# check-all sources: geometry/src/gear.cpp tools/ui-gear-test.sh
# The rest of the Gear panel's UI test (mitcad#6062): tools/ui-gear-test.sh
# run with UI_GEAR_PART=kinds, which makes the kinds whose teeth take the
# longest (cycloidal teeth and their rack, a worm with a plain and a
# throated wheel, a crown gear, a hypocycloid disc and its pin rings, a
# spiral bevel pair) in one start, so that ui-gear itself stays under a
# bundle check's 100 s. Run twice a day (tools/test-categories.tsv). Change
# the script, not this file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-gear-kinds-test.sh

UI_GEAR_PART=kinds
# shellcheck source=tools/ui-gear-test.sh
source "$(dirname "$0")/ui-gear-test.sh"
