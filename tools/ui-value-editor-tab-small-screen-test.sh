#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/CommandPresenter.hpp app/framework/ManipulatorOverlay.cpp
# check-all sources: app/commands/ConstructCommands.cpp tools/cli
# check-all sources: tools/ui-scripts/value-editor-tab.mitcad-ui tools/ui-scripts/value-editor-tab.json
# check-all sources: tools/ui-value-editor-tab-test.sh
# check-all sources: app/framework/TestDriver.cpp
# Tab in the 3D View's value editor (tools/ui-value-editor-tab-test.sh, both
# layouts) on the Windows build VM's screen, 1024 x 768 (mitcad#6351): the
# second point's arrows lie beside the card, which its row makes higher.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-value-editor-tab-small-screen-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export UI_SCREEN_WIDTH=1024 UI_SCREEN_HEIGHT=768
exec bash "$here/ui-value-editor-tab-test.sh"
