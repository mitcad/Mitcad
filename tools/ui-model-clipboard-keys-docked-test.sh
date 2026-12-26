#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-model-clipboard-keys-test.sh
# check-all sources: app/MainWindowClipboardKeys.cpp app/MainWindowContextMenu.cpp app/MainWindow.cpp
# check-all sources: app/browser/BrowserController.cpp app/browser/BrowserPanel.cpp app/framework/KeyPosition.cpp
# check-all sources: app/sketch/SketchClipboard.cpp app/files/LockController.cpp
# check-all sources: app/framework/TestDriver.cpp tools/cli
# check-all sources: tools/ui-scripts/model-clipboard-keys.mitcad-ui tools/ui-scripts/model-clipboard-keys.json
# check-all sources: tools/ui-scripts/model-clipboard-keys-owner.json
# The Docked pass of tools/ui-model-clipboard-keys-test.sh, a test of its
# own (mitcad#6585): that script with the app in the Docked layout, on a
# design whose root has the Assembly policy.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-model-clipboard-keys-docked-test.sh
UI_LAYOUT_PASS=docked
# shellcheck source=tools/ui-model-clipboard-keys-test.sh
source "$(dirname "$0")/ui-model-clipboard-keys-test.sh"
