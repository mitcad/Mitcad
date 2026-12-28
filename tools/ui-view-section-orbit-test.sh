#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-view-test.sh
# check-all sources: app/view app/OcctViewer.cpp app/OcctViewer.hpp
# check-all sources: tools/cli
# Section Analysis' caps, and a drag on the orientation cube past the edge of
# the screen and a short one (mitcad#1281, mitcad#4234): parts of
# tools/ui-view-test.sh, a test of their own twice a day (mitcad#6063,
# tools/test-categories.tsv). An orbit in the view past the edge is in
# tools/ui-orbit-screens-test.sh.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-view-section-orbit-test.sh
UI_VIEW_PART=section-orbit
# shellcheck source=tools/ui-view-test.sh
source "$(dirname "$0")/ui-view-test.sh"
