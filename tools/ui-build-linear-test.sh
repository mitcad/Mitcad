#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/build app/commands/BuildCommands.cpp app/framework app/library app/OcctViewer.cpp
# check-all sources: core/model/src/build core/model-build core/model-api/src core/vcs/src/library tools/cli tools/ui-build-test.sh
# Linear Component and the brace by Tilt of the BUILD tab's UI test
# (mitcad#6235): tools/ui-build-test.sh run with UI_BUILD_PART=linear, which
# makes its part 6 (a rail, a carriage on it and a slider on two sides of a
# profile, each chosen in the part picker, the rail in the Cut List, a brace
# on the profile's side), so that ui-build itself stays under a bundle
# check's 100 s on a loaded machine. Run twice a day
# (tools/test-categories.tsv). Change the script, not this file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-linear-test.sh

UI_BUILD_PART=linear
# shellcheck source=tools/ui-build-test.sh
source "$(dirname "$0")/ui-build-test.sh"
