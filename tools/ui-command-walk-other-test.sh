#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/TestDriverWalk.cpp app/framework/WalkSettle.hpp
# check-all sources: app/commands app/files/FileCommands.cpp tools/ui-scripts/command-walk.mitcad-ui
# check-all sources: app/framework/Language.cpp tools/translations/check-lookups.py tools/ui-command-walk-lib.sh
# check-all time limit: 282 (mitcad#4802: its share of the walk's known-good 530 s (the most of 5.-8.12.2026) by its walked items (an enabled command 1, a disabled one or a menu 0.2, a row 0.5), about 177 s with its start; a quarter more and 60 s)
# The command walk's part "other" (mitcad#4802): every other command opened and closed again (but those that end the design, the window or the app), the sections of
# tools/ui-scripts/command-walk.mitcad-ui that name it, in a start of MitCad
# of its own (ui_command_walk other, tools/ui-command-walk-lib.sh). Its
# translation lookups go to check-all, which refreshes
# app/translations/lookups.tsv from all the parts'.
#
# Runs headless on Xvfb (see ui-test-lib.sh); its time limit stops it with
# the application's log kept.
# Usage: tools/ui-command-walk-other-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-command-walk-lib.sh"
ui_command_walk other
