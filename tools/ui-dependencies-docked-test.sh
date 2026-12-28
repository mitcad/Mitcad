#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-dependencies-test.sh
# check-all sources: app/browser/DependenciesDialog.cpp app/browser/DependenciesDialog.hpp
# check-all sources: app/browser/BrowserController.cpp app/MainWindowContextMenu.cpp
# check-all sources: app/browser/TimelineHistoryList.cpp app/browser/TimelineWidget.cpp
# check-all sources: core/model-commands/src/document/dependencies.rs core/model-api/src/dependencies.rs
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: app/MainWindowUsedGeometry.cpp app/framework/BodyParts.cpp app/view/FramedCorners.hpp
# check-all sources: app/view/ViewReveal.cpp core/model-commands/src/document/dependency_geometry.rs
# check-all sources: tools/ui-scripts/dependencies.mitcad-ui tools/ui-scripts/dependencies.json
# check-all sources: tools/ui-scripts/dependencies-assembly.json
# The Docked pass of tools/ui-dependencies-test.sh, a test of its own twice
# a day (mitcad#7280, tools/test-categories.tsv): that script with the app in
# the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-dependencies-docked-test.sh
UI_LAYOUT_PASS=docked
# shellcheck source=tools/ui-dependencies-test.sh
source "$(dirname "$0")/ui-dependencies-test.sh"
