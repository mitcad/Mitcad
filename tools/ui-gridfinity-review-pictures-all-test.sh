#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-gridfinity-review-pictures-test.sh tools/ui-gridfinity-review-look.sh
# check-all sources: tools/ui-scripts/gridfinity-review-library.mitcad-ui tools/ui-scripts/gridfinity-review-design.mitcad-ui
# check-all sources: tools/ui-scripts/gridfinity-review-thumbnail.mitcad-ui tools/ui-scripts/gridfinity-review-tiles.mitcad-ui
# check-all sources: tools/libraries/gridfinity tools/libraries/script_designs.py tools/libraries/view_preview.py
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPanel.hpp
# check-all sources: app/framework/CommandPanelHeader.cpp app/framework/CheckRow.cpp
# Every picture of the Gridfinity review's look (mitcad#5767): the Floating
# and the Docked layout, narrow and wide, light and dark, and the loading
# tiles, checked as tools/ui-gridfinity-review-pictures-test.sh checks its
# bundle variants. A test of the twice-daily category
# (tools/test-categories.tsv): the look's whole run of some 18 app starts
# took 200 to 340 s of a bundle check, which runs the narrow Floating
# window's light and dark only (mitcad#5989). Its pictures go to
# <log folder>/ui-gridfinity-review-pictures-all (or
# build/ui-gridfinity-review-pictures-all), the look review's set.
#
# Runs headless on Xvfb (see ui-test-lib.sh, through the look script).
# Usage: tools/ui-gridfinity-review-pictures-all-test.sh
REVIEW_ALL=1
# shellcheck source=tools/ui-gridfinity-review-pictures-test.sh
source "$(dirname "$0")/ui-gridfinity-review-pictures-test.sh"
