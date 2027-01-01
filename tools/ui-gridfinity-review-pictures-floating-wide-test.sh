#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-gridfinity-review-look.sh tools/ui-gridfinity-review-pictures-lib.sh
# check-all sources: tools/ui-scripts/gridfinity-review-library.mitcad-ui tools/ui-scripts/gridfinity-review-design.mitcad-ui
# check-all sources: tools/ui-scripts/gridfinity-review-thumbnail.mitcad-ui
# check-all sources: tools/ui-scripts/gridfinity-review-tiles.mitcad-ui tools/ui-scripts/gridfinity-review-lidded.mitcad-ui
# check-all sources: tools/ui-scripts/gridfinity-review-lidded.json tools/ui-scripts/gridfinity-review-lidded-colors.json
# check-all sources: tools/libraries/gridfinity tools/libraries/script_designs.py tools/libraries/view_preview.py
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPanel.hpp
# check-all sources: app/framework/CommandPanelHeader.cpp app/framework/CheckRow.cpp
# Every picture of the Gridfinity review's look (mitcad#5767) in the Floating
# layout's wide window, light and dark, and their checks
# (ui_gridfinity_review_pictures, tools/ui-gridfinity-review-pictures-lib.sh).
# The look takes the loading tiles and the lidded bin's hinge and latch
# (mitcad#7933) in this layout and width alone, so they are here too.
#
# Runs headless on Xvfb (see ui-test-lib.sh, through the look script).
# Usage: tools/ui-gridfinity-review-pictures-floating-wide-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-gridfinity-review-pictures-lib.sh
. "$here/ui-gridfinity-review-pictures-lib.sh"
ui_gridfinity_review_pictures floating wide
