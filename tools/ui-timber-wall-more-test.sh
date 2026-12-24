#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/build app/commands/BuildCommands.cpp app/library app/PickContext.cpp core/model-build core/model-api/src
# check-all sources: tools/cli tools/ui-timber-lib.sh tools/ui-timber-wall-test.sh
# The rest of Wall's UI test on another wall frame (mitcad#6062):
# tools/ui-timber-wall-test.sh run with UI_TIMBER_WALL_PART=more, which makes
# its sections 7 (Timber Frame opens the Openings window with a wall's
# openings) and 8 (Lapped plates near a wall's end, remembered, and a butt
# corner from its end face), so that ui-timber-wall itself stays under a
# bundle check's 100 s. Run twice a day (tools/test-categories.tsv). Change
# the script, not this file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timber-wall-more-test.sh

UI_TIMBER_WALL_PART=more
# shellcheck source=tools/ui-timber-wall-test.sh
source "$(dirname "$0")/ui-timber-wall-test.sh"
