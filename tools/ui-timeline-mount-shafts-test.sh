#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-timeline-mount-shafts-test.sh tools/ui-timeline-mount-cell-test.sh
# check-all sources: app/browser/TimelineWidget.cpp app/browser/TimelineHistoryList.cpp app/browser/MountRows.cpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: app/commands/BuildMountCommand.cpp app/build/MainWindowMountView.cpp
# check-all sources: core/model-build/src/mount_sets.rs core/model-build/src/mount_shaft.rs
# check-all sources: core/model-build/src/mount.rs core/model-api/src/build.rs tools/cli
# check-all sources: tools/ui-scripts/timeline-mount-shafts.mitcad-ui tools/ui-scripts/timeline-mount-shafts.json
# Two shafts and a bracket that one Mount Component panel mounted with
# Shift + click on Mount are one cell of the timeline and one row of the
# History list (mitcad#7457), a shaft mounted again in the panel one mount of
# them: tools/ui-scripts/timeline-mount-shafts.mitcad-ui on a design of its
# own, run by tools/ui-timeline-mount-cell-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-timeline-mount-shafts-test.sh
UI_MOUNT_SCRIPT=timeline-mount-shafts
UI_MOUNT_DESIGN=timeline-mount-shafts
# shellcheck source=tools/ui-timeline-mount-cell-test.sh
source "$(dirname "$0")/ui-timeline-mount-cell-test.sh"
