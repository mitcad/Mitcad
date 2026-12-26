#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/TestDriverWalk.cpp app/framework/WalkSettle.hpp
# check-all sources: app/commands app/files/FileCommands.cpp tools/ui-scripts/command-walk.mitcad-ui
# check-all sources: app/framework/Language.cpp tools/translations/check-lookups.py tools/ui-command-walk-lib.sh
# check-all sources: app/icons
# check-all time limit: 200 (mitcad#4802: its share of the walk's known-good 530 s (the most of 5.-8.12.2026) by its walked items (an enabled command 1, a disabled one or a menu 0.2, a row 0.5), about 54 s with its start; a quarter more and 60 s; with the drawing's section, moved here from the part "sketch" by mitcad#5989, about 110 s of that time)
# The command walk's part "menus" (mitcad#4802): every menu of the window filled and the Browser's context menus on a design with a body and a sketch, then a drawing's commands and its Browser rows in a drawing (mitcad#5989), the sections of
# tools/ui-scripts/command-walk.mitcad-ui that name it, in a start of MitCad
# of its own (ui_command_walk menus, tools/ui-command-walk-lib.sh). Its
# translation lookups go to check-all, which refreshes
# app/translations/lookups.tsv from all the parts'. It alone of the parts
# declares app/icons (mitcad#5952): every part fails on a command's icon key
# without its SVG, and this, the shortest part, is the one a scoped check
# selects when only an icon file changed.
#
# Runs headless on Xvfb (see ui-test-lib.sh); its time limit stops it with
# the application's log kept.
# Usage: tools/ui-command-walk-menus-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-command-walk-lib.sh"
ui_command_walk menus
