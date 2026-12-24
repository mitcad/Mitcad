#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-sketch-create-menu-test.sh
# check-all sources: app/framework/Ribbon.cpp app/framework/Ribbon.hpp app/framework/Command.hpp
# check-all sources: app/commands/SketchCommands.cpp app/commands/CreateCommands.cpp
# check-all sources: app/commands/PatternCommands.cpp app/commands/PointPatternCommands.cpp
# check-all sources: app/commands/GearCommands.cpp app/commands/PulleyCommands.cpp app/commands/BearingCommands.cpp
# check-all sources: app/framework/ToolbarPins.cpp app/framework/ToolbarPins.hpp app/framework/ShortcutDialog.cpp
# check-all sources: app/MainWindowNavigationBar.cpp app/view/NavigationBar.cpp
# check-all sources: app/resources/layout/default.json
# The Docked pass of tools/ui-sketch-create-menu-test.sh, a test of its
# own twice a day (mitcad#6063, tools/test-categories.tsv): that script with
# the app in the Docked layout,
# with Change Keyboard Shortcut… from a menu row and without the narrow window.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-create-menu-docked-test.sh
UI_LAYOUT_PASS=docked
# shellcheck source=tools/ui-sketch-create-menu-test.sh
source "$(dirname "$0")/ui-sketch-create-menu-test.sh"
