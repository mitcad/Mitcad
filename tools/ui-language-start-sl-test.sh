#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/translations/languages.txt app/translations/mitcad_sl.ts app/translations/qt_dialogs_sl.ts
# check-all sources: cmake/Translations.cmake tools/translations app/framework/Language.cpp
# check-all sources: app/framework/TestDriverWalk.cpp app/framework/Ribbon.cpp
# check-all sources: app/files/MainWindowFiles.cpp app/framework/Dialogs.cpp
# check-all sources: tools/ui-scripts/language-start.mitcad-ui tools/ui-language-start-lib.sh tools/ui-language-start-log.sh
# Start the Slovenian interface and check its menus and file dialog on Xvfb.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-language-start-lib.sh"
ui_language_start sl
