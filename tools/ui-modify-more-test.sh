#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands app/framework/CommandSessionPicks.cpp app/framework/CommandSession.cpp app/browser/LibraryPicker.cpp
# check-all sources: tools/cli tools/ui-modify-test.sh
# The rest of the MODIFY group's UI test (mitcad#6062): tools/ui-modify-test.sh
# run with UI_MODIFY_PART=more, which makes Replace Face onto another
# body's cylinder, Move/Copy, Combine, Align, Split Body, the Material
# tool, Physical Properties and Appearance on designs mitcad-cli makes, so
# that ui-modify itself stays under a bundle check's 100 s. Run twice a day
# (tools/test-categories.tsv). Change the script, not this file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-modify-more-test.sh [screenshot.png]

UI_MODIFY_PART=more
# shellcheck source=tools/ui-modify-test.sh
source "$(dirname "$0")/ui-modify-test.sh"
