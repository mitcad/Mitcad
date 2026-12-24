#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Language.cpp app/framework/Language.hpp app/framework/CommandSearch.cpp
# check-all sources: app/framework/CommandSearchRank.cpp app/framework/CommandSearchRank.hpp
# check-all sources: app/framework/Ribbon.cpp app/main.cpp app/view/ViewController.cpp app/translations cmake/Translations.cmake
# check-all sources: tools/translations app/framework/TestDriver.cpp tools/ui-scripts/language-pt_PT.mitcad-ui
# check-all sources: tools/ui-scripts tools/ui-language-lib.sh
# check-all sources: tools/ui-language-start-log.sh app/framework/TestDriverWalk.cpp app/files/MainWindowFiles.cpp app/framework/Dialogs.cpp
# check-all sources: app/framework/ModelMessages.cpp app/framework/ModelMessages.hpp app/framework/ModelMessageTemplates.cpp
# check-all time limit: 101 (mitcad#4802: its two starts, Docked and Floating, at the known-good 16.1 s a start of tools/ui-language-test.sh, the 273 s of its 17 starts of 5.-8.12.2026 at the most; a quarter more and 60 s)
# The real UI started with --language pt_PT (mitcad#4802, a test of its own
# in place of its run in tools/ui-language-test.sh): its tabs, the command
# search and a translated model message (tools/ui-scripts/language-pt_PT.mitcad-ui),
# in the layouts its script names (ui_language_part, tools/ui-language-lib.sh); its first start
# also makes the language's start checks (ui_language_start_run, mitcad#6038).
# A new language of app/translations/languages.txt gets a copy of this file
# with its code (docs/translations.md, "Adding a language").
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-language-pt_PT-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-language-lib.sh"
trap 'ui_cleanup' EXIT
ui_language_part pt_PT
