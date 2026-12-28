#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/MeshToolsCommands.cpp app/commands/ModifyCommands.cpp
# check-all sources: core/model-leaves/src/mesh_tools core/model/src/features/mesh_tools.rs
# check-all sources: core/model/src/document/mesh_sections.rs core/model-api/src/mesh_tools.rs tools/cli
# check-all sources: tools/ui-scripts/mesh-tools.mitcad-ui tools/ui-scripts/mesh-tools.json
# check-all sources: app/resources/layout/default.json app/framework/Ribbon.cpp
# check-all sources: tools/ui-mesh-tools-test.sh
# check-all sources: app/framework/TestDriver.cpp
# tools/ui-mesh-tools-test.sh on the Windows build VM's screen, 1024 x 768
# (mitcad#7618), where its Windows twin failed before 0.98.0 while it passed
# on the larger screen. The mesh tools' panels: Remove Region's lasso is
# drawn in the room that the command's card and the Browser leave there.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-mesh-tools-small-screen-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
export UI_SCREEN_WIDTH=1024 UI_SCREEN_HEIGHT=768
exec bash "$here/ui-mesh-tools-test.sh"
