#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands app/framework/CommandSessionPicks.cpp app/framework/CommandSession.cpp
# check-all sources: tools/ui-modify-test.sh
# The fillet options of the MODIFY group's UI test (mitcad#6062):
# tools/ui-modify-test.sh run with UI_MODIFY_PART=fillets, which makes the
# asymmetric, G2 and variable fillets, Press Pull on a fillet's face, the
# miter corners, and Fillet and Chamfer of All Edges (mitcad#793) on the
# demo's block, so that ui-modify itself stays under a bundle check's 100 s.
# Run twice a day (tools/test-categories.tsv). Change the script, not this
# file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-modify-fillets-test.sh [screenshot.png]

UI_MODIFY_PART=fillets
# shellcheck source=tools/ui-modify-test.sh
source "$(dirname "$0")/ui-modify-test.sh"
