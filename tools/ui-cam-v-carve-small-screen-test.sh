#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/cam/MainWindowCam.cpp core/model-cam/src/document/cam/typed_text.rs
# check-all sources: core/model-cam/src/document/cam.rs core/model/src/cam core/model-cam/src/cam core/cam/src/ops/vcarve.rs
# check-all sources: app/commands/FontInput.cpp app/sketch/FontFiles.cpp core/model/data/fonts
# check-all sources: tools/ui-scripts/cam-v-carve.mitcad-ui tools/ui-scripts/cam-v-carve.json tools/cli
# check-all sources: tools/ui-cam-v-carve-test.sh
# check-all sources: app/framework/TestDriver.cpp app/browser/BrowserPanel.cpp
# V-Carve's texts and sketches (tools/ui-cam-v-carve-test.sh) on the
# Windows build VM's screen, 1024 x 768 (mitcad#6351), in the Docked and the
# Floating layout. The Browser shows few rows there: a row the steps click
# is scrolled into sight first, never clicked where it was before.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-cam-v-carve-small-screen-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export UI_SCREEN_WIDTH=1024 UI_SCREEN_HEIGHT=768
status=0
echo '=== The Docked layout on a screen of 1024 x 768'
bash "$here/ui-cam-v-carve-test.sh" || status=1
echo '=== The Floating layout on a screen of 1024 x 768'
UI_CHROME=floating bash "$here/ui-cam-v-carve-test.sh" || status=1
exit $status
