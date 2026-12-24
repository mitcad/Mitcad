#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/build app/commands/BuildCommands.cpp app/framework app/library app/OcctViewer.cpp
# check-all sources: core/model/src/build core/model-build core/model-api/src core/vcs/src/library tools/cli tools/ui-build-test.sh
# The BUILD tab and the first profiles of a new design (mitcad#6235):
# tools/ui-build-test.sh run with UI_BUILD_PART=first, which makes its parts
# 1 and 2 (the tab's groups; a profile at the origin, one flush on its side,
# one mitered at its end), so that ui-build itself, 3 to 7, stays under a
# bundle check's 100 s on a loaded machine. Both run in the bundles. Change
# the script, not this file.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-build-first-test.sh

UI_BUILD_PART=first
# shellcheck source=tools/ui-build-test.sh
source "$(dirname "$0")/ui-build-test.sh"
