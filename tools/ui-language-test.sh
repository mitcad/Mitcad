#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/Language.cpp app/framework/Language.hpp app/framework/CommandSearch.cpp
# check-all sources: app/framework/CommandSearchRank.cpp app/framework/CommandSearchRank.hpp
# check-all sources: app/framework/Ribbon.cpp app/main.cpp app/view/ViewController.cpp app/translations cmake/Translations.cmake
# check-all sources: tools/translations app/framework/TestDriver.cpp tools/ui-scripts/language-fi.mitcad-ui
# check-all sources: tools/ui-scripts/language-en.mitcad-ui tools/ui-scripts/language-pseudo.mitcad-ui
# check-all sources: tools/ui-scripts/language-en-chosen.mitcad-ui
# check-all sources: tools/ui-scripts tools/ui-language-lib.sh
# check-all sources: app/framework/ModelMessages.cpp app/framework/ModelMessages.hpp app/framework/ModelMessageTemplates.cpp
# check-all sources: tools/ui-language-start-log.sh app/translations/languages.txt app/framework/TestDriverWalk.cpp
# check-all sources: app/files/MainWindowFiles.cpp app/framework/Dialogs.cpp
# check-all time limit: 141 (mitcad#4802: its four starts at the known-good 16.1 s a start, the 273 s of the 17 starts of 5.-8.12.2026 at the most; a quarter more and 60 s)
# Start the real UI in English by default, with --language en over a stored
# Finnish preference, in Finnish and in the pseudo-language where it is
# available. Each language checks its labels, search and a translated model
# message; the start with --language en only its labels, as the default
# start has made the rest. In English and Finnish the command search
# outside a sketch also shows how to open one when the sketch tools match
# best, and selects nothing; in Finnish, in a sketch, the best sketch tool
# is selected (mitcad#1681). The Finnish start also makes Finnish's start checks
# (mitcad#6038, ui_language_start_run of tools/ui-language-lib.sh, in place
# of a start test of its own, mitcad#2793): its menus and
# Qt's file dialog in Finnish, nothing of MitCad's untranslated.
# English and Finnish run in the Docked layout (their scripts name no
# layout): the tabs and the command search of the layout the tests start in
# by default, for the default language and the first translated one, where
# the languages marked "# Layouts: Floating" check the Floating layout's.
# Every other
# language of languages.txt runs as a test of its own
# (tools/ui-language-<code>-test.sh, tools/ui-language-lib.sh, mitcad#4802),
# which makes its start checks too; this test fails while a language has
# none.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-language-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
. "$here/ui-language-lib.sh"
trap 'ui_cleanup' EXIT
CONF=$UI_LANGUAGE_CONF

# Each language's test is a UI test of its own, which makes its start checks
# too (mitcad#6038): a language of the list without one would never be
# started on Linux.
while read -r code _; do
  case $code in '' | '#'* | en) continue ;; esac
  [ "$code" = fi ] || [ -f "$here/ui-language-$code-test.sh" ] ||
    ui_fail "$code: no tools/ui-language-$code-test.sh (a copy of ui-language-de-test.sh with the code)"
done < "$here/../app/translations/languages.txt"
echo "ok   every language of languages.txt has its language test"

ui_start_display

[ "${MITCAD_LANGUAGE:-}" = en ] || ui_fail "the test library does not set MITCAD_LANGUAGE=en"
export MITCAD_TEST_LANGUAGE_REASON=MITCAD_LANGUAGE
ui_language_run default language-en
echo "ok   default: English, as every UI test starts"

mkdir -p "$(dirname "$CONF")"
printf '[interface]\nlanguage=fi\n' > "$CONF"
export MITCAD_TEST_LANGUAGE_REASON=--language
ui_language_run en language-en-chosen --language=en
echo "ok   en: --language en over a stored Finnish preference"

ui_language_start_run fi fi language-fi --language=fi
grep -q '^language=en$' "$CONF" || ui_fail "fi: English is not saved as interface/language"
echo "ok   fi: Finnish tabs, the command search by the English name, the preference saved"

# English and Finnish in the Floating layout too, when their scripts ask
# for it (the other languages' tests do so for theirs).
ui_language_floating en
ui_language_floating fi

translations=$(dirname "$UI_APP")/translations
if [ -f "$translations/mitcad_xx.qm" ]; then
  ui_language_run pseudo language-pseudo --language=xx
  echo "ok   pseudo: every text marked and longer, no group caption cut"
else
  echo "skip pseudo: no $translations/mitcad_xx.qm (not a test build)"
fi

ui_finish 'UI language test'
