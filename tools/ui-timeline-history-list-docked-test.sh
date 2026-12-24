#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-timeline-history-list-test.sh
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineWidget.hpp
# check-all sources: app/browser/TimelineHistoryList.cpp app/browser/TimelineHistoryList.hpp
# check-all sources: app/browser/MainWindowTimelineList.cpp app/browser/BrowserRows.hpp
# check-all sources: app/browser/BrowserPanel.cpp app/browser/BrowserPreferences.cpp app/browser/BrowserController.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp app/view/ViewController.cpp app/MainWindowDocks.cpp
# check-all sources: app/framework/GlassCard.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: app/framework/FloatingLayout.cpp app/framework/FloatingLayout.hpp
# check-all sources: tools/ui-scripts/timeline-history-list.mitcad-ui
# check-all sources: tools/ui-scripts/timeline-history-list-docked.mitcad-ui
# check-all sources: tools/ui-scripts/timeline-history-list.json
# check-all sources: tools/ui-scripts/timeline-history-list-drag.mitcad-ui
# check-all sources: tools/ui-scripts/timeline-history-list-planes.json
# check-all sources: app/framework/TestDriverPointer.cpp app/projects/ProjectsPanel.cpp
# check-all sources: app/MainWindowJobs.cpp
# The Docked pass of tools/ui-timeline-history-list-test.sh, a test of its
# own twice a day (mitcad#6063, tools/test-categories.tsv): that script with
# the app in the Docked layout, on its Docked input script.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timeline-history-list-docked-test.sh
UI_LAYOUT_PASS=docked
# shellcheck source=tools/ui-timeline-history-list-test.sh
source "$(dirname "$0")/ui-timeline-history-list-test.sh"
