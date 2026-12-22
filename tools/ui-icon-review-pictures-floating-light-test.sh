#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-icon-review-look.sh tools/ui-icon-review-pictures-lib.sh tools/cli
# check-all sources: app/icons app/framework/Icons.cpp app/framework/IconSizeStyle.cpp app/framework/Theme.cpp
# check-all sources: app/framework/AppTheme.cpp app/framework/Ribbon.cpp app/framework/RibbonLabels.cpp
# check-all sources: app/framework/BandTable.hpp app/framework/CommandIconGrid.cpp app/MainWindowContextMenu.cpp
# check-all sources: app/browser app/view/AnnotationsWindow.cpp app/MainWindowStart.cpp app/framework/TestDriver.cpp
# The icon review's look pictures in the Floating layout on the light
# theme, taken by the checks (mitcad#5640): tools/ui-icon-review-look.sh
# for this state, with a folder in the test's log folder as its <dir>, and
# every picture it names checked as taken by this run
# (icon_review_pictures, tools/ui-icon-review-pictures-lib.sh).
#
# Runs headless on Xvfb (see ui-test-lib.sh, through the look script).
# Usage: tools/ui-icon-review-pictures-floating-light-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-icon-review-pictures-lib.sh"
icon_review_pictures floating-light
