#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/view app/OcctViewer.cpp app/OcctViewer.hpp
# check-all sources: tools/cli tools/ui-test-lib.sh tools/ui-orbit-screens-test.sh
# An orbit past the edge of the screen on two screens side by side at
# device pixel ratio 2 (mitcad#2188): tools/ui-orbit-screens-test.sh run
# with UI_SCALE=2, where the right screen's global positions start at 3200
# (Qt keeps a screen's origin in device pixels) and the jump is taken in
# the widget's coordinates; that script's header says what runs at this
# ratio. A test of the twice-daily category (tools/test-categories.tsv;
# mitcad#5989): its window of four times the pixels, drawn in software,
# is slow in a bundle check.
#
# Runs headless on Xvfb (see ui-test-lib.sh); needs xrandr.
# Usage: tools/ui-orbit-screens-ratio2-test.sh
UI_SCALE=2
# shellcheck source=tools/ui-orbit-screens-test.sh
source "$(dirname "$0")/ui-orbit-screens-test.sh"
