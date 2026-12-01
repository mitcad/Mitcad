#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/translations/languages.txt app/translations/mitcad_pt_BR.ts
# check-all sources: cmake/Translations.cmake tools/translations app/framework/Language.cpp
# check-all sources: app/framework/TestDriverWalk.cpp app/framework/Ribbon.cpp
# check-all sources: app/files/MainWindowFiles.cpp app/framework/Dialogs.cpp
# check-all sources: tools/ui-scripts/language-start.mitcad-ui tools/ui-language-start-lib.sh tools/ui-language-start-log.sh
# The Brazilian Portuguese interface's start test (mitcad#2652; a start test in place of
# its walk since mitcad#2793): ui_language_start pt_BR
# (tools/ui-language-start-lib.sh), a UI test of its own so that each
# language's start test runs beside the others with its own time limit and
# log. A new language of app/translations/languages.txt gets a copy of this
# file with its code (docs/translations.md, "Adding a language").
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-language-start-pt_BR-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-language-start-lib.sh"
ui_language_start pt_BR
