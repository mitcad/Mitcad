#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/translations/languages.txt app/translations/mitcad_pt_BR.ts app/translations/model_pt_BR.ts
# check-all sources: cmake/Translations.cmake tools/translations app/framework/Language.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/TestDriverWalk.cpp app/commands app/files/FileCommands.cpp
# check-all sources: tools/ui-scripts/language-walk.mitcad-ui tools/ui-language-walk-lib.sh tools/ui-language-walk-log.sh
# The Brazilian Portuguese interface walked (mitcad#2652): ui_language_walk pt_BR
# (tools/ui-language-walk-lib.sh), a UI test of its own so that each
# language's walk runs beside the others with its own time limit and log.
# A new language of app/translations/languages.txt gets a copy of this file
# with its code (docs/translations.md, "Adding a language").
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-language-walk-pt_BR-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-language-walk-lib.sh"
ui_language_walk pt_BR
