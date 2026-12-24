#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: tools/ui-pick-test.sh
# check-all sources: app/PickContext.cpp app/PickContext.hpp app/OcctViewer.cpp app/OcctViewer.hpp app/view
# check-all sources: tools/cli app/framework app/commands/FilletCommands.cpp
# A click in a face's middle picks the face (mitcad#29), and in Fillet and
# Chamfer a picked face leaves its edges available (mitcad#669), with the
# previews' times printed (mitcad#1005). A part of tools/ui-pick-test.sh, a
# test of its own (mitcad#6239).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pick-faces-test.sh
UI_PICK_PART=faces
# shellcheck source=tools/ui-pick-test.sh
source "$(dirname "$0")/ui-pick-test.sh"
