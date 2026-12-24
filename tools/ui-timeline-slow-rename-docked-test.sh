#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-timeline-slow-rename-test.sh
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineWidget.hpp
# check-all sources: app/browser/TimelineHistoryList.cpp app/browser/TimelineHistoryList.hpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserController.hpp
# check-all sources: app/browser/MainWindowTimelinePanel.cpp app/browser/TimelineWindow.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestSync.cpp tools/cli
# check-all sources: tools/ui-scripts/timeline-slow-rename.mitcad-ui
# check-all sources: tools/ui-scripts/timeline-slow-rename-list.mitcad-ui
# check-all sources: tools/ui-scripts/timeline-slow-rename.json
# The Docked pass of tools/ui-timeline-slow-rename-test.sh, a test of its
# own twice a day (mitcad#6063, tools/test-categories.tsv): that script with
# the app in the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timeline-slow-rename-docked-test.sh
UI_LAYOUT_PASS=docked
# shellcheck source=tools/ui-timeline-slow-rename-test.sh
source "$(dirname "$0")/ui-timeline-slow-rename-test.sh"
