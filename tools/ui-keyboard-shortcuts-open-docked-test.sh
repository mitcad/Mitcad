#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all docked pass of: keyboard-shortcuts-open
# The Docked pass of tools/ui-keyboard-shortcuts-open-test.sh (mitcad#5991,
# mitcad#7828), a test of its own in the twice-daily category
# (tools/test-categories.tsv): the script run as
# ui-keyboard-shortcuts-open-docked, which makes its first start Docked and
# its second Floating (tools/ui-test-lib.sh, UI_LAYOUT_PASS). Change the
# script, not this file. check-all takes the script's sources and time
# limit for it.
UI_PASS_SUFFIX=-docked
UI_PASS_OF=$(dirname "$0")/ui-keyboard-shortcuts-open-test.sh
# shellcheck source=tools/ui-keyboard-shortcuts-open-test.sh
source "$UI_PASS_OF"
