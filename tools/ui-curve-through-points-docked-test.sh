#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all docked pass of: curve-through-points
# The Docked passes of tools/ui-curve-through-points-test.sh (mitcad#5991), a test of
# their own in the twice-daily category (tools/test-categories.tsv): the
# script run as ui-curve-through-points-docked, which makes its Docked passes
# and starts the app Docked where the script leaves the layout to the
# default (tools/ui-test-lib.sh, UI_LAYOUT_PASS, ui_layout_pass and
# ui_layout_part). Written by tools/ui-docked-split.py: change the
# script, not this file. check-all takes the script's sources and time
# limit for it.
UI_PASS_SUFFIX=-docked
UI_PASS_OF=$(dirname "$0")/ui-curve-through-points-test.sh
# shellcheck source=tools/ui-curve-through-points-test.sh
source "$UI_PASS_OF"
