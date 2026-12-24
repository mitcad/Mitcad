#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-create-test.sh app/commands app/sketch app/framework/CommandPanel.cpp
# check-all sources: core/model/src/features/thread.rs tools/cli
# The second part of tools/ui-create-test.sh (mitcad#5989: every test in
# the bundle checks at most 100 s), twice a day (tools/test-categories.tsv):
# Emboss wrapped onto a rod with its offsets typed and dragged, edited and
# sunk; Emboss projected onto a ball; Thread on a 5 mm hole picked in the
# open command and selected before it, a custom two-start thread, a
# rod's cosmetic thread edited to modelled with clearance and end chamfers,
# and beside it Box, Cylinder, Sphere and Torus (mitcad#6235).
# The script's header names each step.
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-create-more-test.sh
export UI_CREATE_PART=more
# shellcheck source=tools/ui-create-test.sh
source "$(dirname "$0")/ui-create-test.sh"
