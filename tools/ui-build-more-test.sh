#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/build app/commands/BuildCommands.cpp app/commands/MoveCommands.cpp app/framework app/library app/OcctViewer.cpp app/printing
# check-all sources: core/model/src/build core/model-build core/model-api/src core/vcs/src/library tools/cli tools/ui-build-test.sh
# The rest of the BUILD tab's UI test (mitcad#5989): tools/ui-build-test.sh
# run with UI_BUILD_PART=more, which makes its parts 2b (the Profile panel
# in the Floating chrome, a Shift + click on a side) and 8 to 14 (the part
# picker, the first favourite, Shift + click, a profile anywhere on a plane
# and Move, Middle of Gap, Length to a face, In line with another profile),
# so that ui-build itself, the main path 3 to 7, stays under a bundle
# check's 100 s. Run twice a day (tools/test-categories.tsv). Change the
# script, not this file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-more-test.sh

UI_BUILD_PART=more
# shellcheck source=tools/ui-build-test.sh
source "$(dirname "$0")/ui-build-test.sh"
