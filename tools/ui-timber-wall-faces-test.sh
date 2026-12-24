#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/build app/commands/BuildCommands.cpp app/library app/PickContext.cpp core/model-build core/model-api/src
# check-all sources: tools/cli tools/ui-timber-lib.sh tools/ui-timber-wall-test.sh
# Wall on other bodies' faces (mitcad#6062): tools/ui-timber-wall-test.sh run
# with UI_TIMBER_WALL_PART=faces, which makes its sections 9 (a Start on a
# solid wall's side and end face, mitcad#524) and 10 (across a long room, its
# plates spliced, mitcad#536), so that ui-timber-wall itself stays under a
# bundle check's 100 s. Run twice a day (tools/test-categories.tsv). Change
# the script, not this file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timber-wall-faces-test.sh

UI_TIMBER_WALL_PART=faces
# shellcheck source=tools/ui-timber-wall-test.sh
source "$(dirname "$0")/ui-timber-wall-test.sh"
