#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-handle-field-focus-cases-test.sh
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSession.hpp
# check-all sources: app/framework/ManipulatorOverlay.cpp app/framework/ManipulatorOverlay.hpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/CommandPresenter.hpp
# check-all sources: app/framework/ParameterField.cpp app/framework/CommandRegistry.cpp
# check-all sources: app/commands app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/handle-field-focus-cases.json tools/ui-scripts/handle-field-focus-cases.mitcad-ui
# check-all sources: tools/ui-scripts/handle-field-focus-small.mitcad-ui
# The Docked passes of tools/ui-handle-field-focus-cases-test.sh, a test of
# their own twice a day (mitcad#6235, tools/test-categories.tsv): that
# script with the app in the Docked layout, its handles and their fields and
# the small window at Text size 150 %.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-handle-field-focus-cases-docked-test.sh
UI_LAYOUT_PASS=docked
# shellcheck source=tools/ui-handle-field-focus-cases-test.sh
source "$(dirname "$0")/ui-handle-field-focus-cases-test.sh"
