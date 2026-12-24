#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-flex-test.sh
# check-all sources: app/commands/FlexCommands.cpp app/commands/FlexRoute.cpp app/commands/FlexRoute.hpp
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionHover.cpp app/framework/Command.hpp
# check-all sources: app/framework/CommandPanel.cpp app/framework/TestDriver.cpp app/browser/DocumentSnapshot.cpp
# check-all sources: core/model-api/src/flex.rs core/model/src/features/flex.rs core/model/src/document/flex.rs
# check-all sources: core/model-base/src/flex.rs geometry/src/flex.cpp
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp
# check-all sources: tools/ui-scripts/flex.mitcad-ui tools/ui-scripts/flex.json tools/cli
# The Docked pass of tools/ui-flex-test.sh, a test of its own twice a day
# (mitcad#6235, tools/test-categories.tsv): that script with the app in the
# Docked layout.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-flex-docked-test.sh
UI_LAYOUT_PASS=docked
# shellcheck source=tools/ui-flex-test.sh
source "$(dirname "$0")/ui-flex-test.sh"
