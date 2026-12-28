#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-timeline-mount-series-test.sh tools/ui-timeline-mount-cell-test.sh
# check-all sources: app/browser/TimelineWidget.cpp app/browser/MountRows.cpp app/browser/BrowserController.cpp
# check-all sources: app/browser/DocumentSnapshot.cpp app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: app/commands/BuildMountCommand.cpp core/model-build/src/mount_sets.rs
# check-all sources: core/model-build/src/mount.rs core/model-api/src/build.rs tools/cli
# check-all sources: tools/ui-scripts/timeline-mount-series.mitcad-ui tools/ui-scripts/build-mount.json
# Three mounts that one Mount Component panel made with Shift + click on
# Mount are one cell of the timeline (mitcad#7328),
# tools/ui-scripts/timeline-mount-series.mitcad-ui on the design of
# tools/ui-timeline-mount-cell-test.sh: a click on the cell shows each
# mount, each edited alone; one taken out and joined again by Undo; a mount
# from a panel opened again in a cell of its own.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timeline-mount-series-test.sh
UI_MOUNT_SCRIPT=timeline-mount-series
# shellcheck source=tools/ui-timeline-mount-cell-test.sh
source "$(dirname "$0")/ui-timeline-mount-cell-test.sh"
