#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-view-resize-test.sh
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp tools/ui-image-stats.py
# check-all sources: app/framework/GraphicsStart.cpp app/framework/DisplayPlatform.cpp
# check-all sources: app/DocumentFrame.cpp app/ViewerVisibility.cpp
# The 3D view and the picks follow a resized window with Qt's own EGL
# context, which OCCT draws with, in the Docked layout: the other run of
# tools/ui-view-resize-test.sh, a test of its own twice a day (mitcad#6063,
# tools/test-categories.tsv).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-view-resize-egl-test.sh
UI_RESIZE_RUN=egl
# shellcheck source=tools/ui-view-resize-test.sh
source "$(dirname "$0")/ui-view-resize-test.sh"
