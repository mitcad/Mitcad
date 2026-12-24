#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-drawing-shows-short-window-test.sh
# check-all sources: app/drawings tools/cli
# The Docked pass of tools/ui-drawing-shows-short-window-test.sh, a test of its
# own twice a day (mitcad#6063, tools/test-categories.tsv): that script with
# the app in the Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-drawing-shows-short-window-docked-test.sh
UI_LAYOUT_PASS=docked
# shellcheck source=tools/ui-drawing-shows-short-window-test.sh
source "$(dirname "$0")/ui-drawing-shows-short-window-test.sh"
