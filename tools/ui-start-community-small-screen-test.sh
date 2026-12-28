#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/StartPage.cpp app/files/StartCommunity.cpp app/files/StartBrowser.cpp
# check-all sources: app/cloud core/cloud core/ffi/src/cloud.rs tools/cli app/MainWindowStart.cpp
# check-all sources: tools/ui-start-community-test.sh
# check-all sources: app/framework/TestDriver.cpp
# check-all sources: tools/ui-scripts/start-community.mitcad-ui
# tools/ui-start-community-test.sh on the Windows build VM's screen, 1024 x
# 768 (mitcad#7618), where its Windows twin failed before 0.98.0 while it
# passed on the larger screen. The Start page's Community row: the projects
# above it push it below the page's edge there, and it is scrolled into
# sight first.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-start-community-small-screen-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export UI_SCREEN_WIDTH=1024 UI_SCREEN_HEIGHT=768
exec bash "$here/ui-start-community-test.sh"
