#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-view-test.sh
# check-all sources: app/view app/OcctViewer.cpp app/OcctViewer.hpp
# check-all sources: tools/cli
# The orientation cube's projection (mitcad#766, mitcad#774, mitcad#2641) in
# the orthographic and the perspective view, each choice of Preferences: a
# part of tools/ui-view-test.sh, a test of its own twice a day (mitcad#6063,
# tools/test-categories.tsv).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-view-cube-projection-test.sh
UI_VIEW_PART=cube-projection
# shellcheck source=tools/ui-view-test.sh
source "$(dirname "$0")/ui-view-test.sh"
