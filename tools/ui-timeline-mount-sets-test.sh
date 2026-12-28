#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-timeline-mount-sets-test.sh tools/ui-timeline-mount-cell-test.sh
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineHistoryList.cpp app/browser/MountCard.cpp
# check-all sources: app/browser/MountRows.cpp app/browser/BrowserController.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: app/MainWindowBrowserHover.cpp app/MainWindowContextMenu.cpp
# check-all sources: app/commands/BuildMountCommand.cpp core/model-build/src/mount_sets.rs
# check-all sources: core/model-build/src/mount_dissolve.rs core/model-api/src/build.rs tools/cli
# check-all sources: tools/ui-scripts/timeline-mount-sets.mitcad-ui tools/ui-scripts/build-mount.json
# Five mounts made by Count are one cell of the strip and one row of the
# History list (mitcad#7328), tools/ui-scripts/timeline-mount-sets.mitcad-ui
# on the design of tools/ui-timeline-mount-cell-test.sh: the tree of its
# mounts in the strip, in the list on hover and in the History list, and
# Take Out of Set, Separate into Features and Delete on the cell, on one
# mount's row, in the Browser and in the view.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timeline-mount-sets-test.sh
UI_MOUNT_SCRIPT=timeline-mount-sets
# shellcheck source=tools/ui-timeline-mount-cell-test.sh
source "$(dirname "$0")/ui-timeline-mount-cell-test.sh"
