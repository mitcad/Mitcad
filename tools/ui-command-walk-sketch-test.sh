#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/TestDriverWalk.cpp app/framework/WalkSettle.hpp
# check-all sources: app/commands app/files/FileCommands.cpp tools/ui-scripts/command-walk.mitcad-ui
# check-all sources: app/framework/Language.cpp tools/translations/check-lookups.py tools/ui-command-walk-lib.sh
# check-all time limit: 264 (mitcad#4802: its share of the walk's known-good 530 s (the most of 5.-8.12.2026) by its walked items (an enabled command 1, a disabled one or a menu 0.2, a row 0.5), about 163 s with its start; a quarter more and 60 s)
# The command walk's part "sketch" (mitcad#4802): the sketch's commands in a sketch (a drawing's commands and its Browser rows are the part "menus"'s since mitcad#5989), the sections of
# tools/ui-scripts/command-walk.mitcad-ui that name it, in a start of MitCad
# of its own (ui_command_walk sketch, tools/ui-command-walk-lib.sh). Its
# translation lookups go to check-all, which refreshes
# app/translations/lookups.tsv from all the parts'.
#
# Runs headless on Xvfb (see ui-test-lib.sh); its time limit stops it with
# the application's log kept.
# Usage: tools/ui-command-walk-sketch-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-command-walk-lib.sh"
ui_command_walk sketch
