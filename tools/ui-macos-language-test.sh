#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/translations app/framework/Language.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/TestDriverWalk.cpp app/commands app/files/FileCommands.cpp
# check-all sources: tools/ui-scripts tools/ui-language-start-log.sh
# Start the shared Qt UI in a language once: first the start's checks
# (mitcad#2793, in place of the language walk): every menu filled in the
# language and Qt's own file dialog with its labels from Qt's catalogue
# (tools/ui-scripts/language-start.mitcad-ui); then the language's own
# script: representative labels and a translated model refusal. As
# ui_language_start_run in tools/ui-language-lib.sh does on Linux. The
# pseudo-language runs its script in the Floating and the Docked layout. The
# commands are walked once, in English (ui-macos-command-walk-test.sh).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
if [ "$#" -ne 3 ]; then
  echo "usage: ui-macos-language-test.sh <app executable> <output> <locale>" >&2
  exit 2
fi
. "$here/ui-macos-lib.sh"
. "$here/ui-language-start-log.sh"
ui_init "$1" "$2"
ui_fixture_documents
locale=$3
smoke="$here/ui-scripts/language-$locale.mitcad-ui"
case "$locale" in
  de|es|fi|fr|pt_BR|vi) smoke="$here/ui-scripts/language-macos-$locale.mitcad-ui" ;;
  xx) smoke="$here/ui-scripts/language-pseudo.mitcad-ui" ;;
esac
if [ ! -f "$smoke" ]; then
  ui_fail "$locale: no language smoke-test script at $smoke"
  exit 1
fi

# The Settings window has no Cancel: Escape does not close it, Command-W does.
export MITCAD_TEST_PREFERENCES_DONE=ctrl+w
UI_TIMEOUT=180
if [ "$locale" = xx ]; then
  if [ -z "${MITCAD_TEST_TRANSLATIONS_DIR:-}" ] || [ ! -s "$MITCAD_TEST_TRANSLATIONS_DIR/mitcad_xx.qm" ]; then
    ui_fail 'pseudo: MITCAD_TEST_TRANSLATIONS_DIR must contain the generated mitcad_xx.qm'
    exit 1
  fi
  for layout in floating docked; do
    MITCAD_TEST_INPUT=$smoke \
      ui_run_app "pseudo-$layout" --ui=qt --no-native-dialogs --no-mcp --language=xx --chrome="$layout"
    ui_expect_log '^TestDriver: done' "pseudo: the $layout language layout test finished"
    [ "$UI_FAILURES" -eq 0 ] || exit 1
  done
  exit 0
fi
start=$here/ui-scripts/language-start.mitcad-ui
steps=$UI_OUT/language-$locale-with-start.mitcad-ui
part=$UI_OUT/language-$locale-start.log
if ! { cat "$start" && echo && cat "$smoke"; } > "$steps"; then
  ui_fail "$locale: the start's steps and the language's could not be put together in $steps"
  exit 1
fi
# The driver logs each step as "TestDriver: line <n>: ..."; the lines of the
# language's own script come after the start's and the empty line.
last=$(($(wc -l < "$start") + 1))
MITCAD_TEST_INPUT=$steps MITCAD_LOG_UNTRANSLATED=1 \
  ui_run_app language --ui=qt --no-native-dialogs --no-mcp --language="$locale"
ui_expect_log '^TestDriver: done' "$locale: the start's and the language's steps finished"
[ "$UI_FAILURES" -eq 0 ] || exit 1
# The log up to the language's own first step is the start's.
awk -v last="$last" '/^TestDriver: line [0-9]+: / { split($3, at, ":"); if (at[1] + 0 > last) exit } { print }' \
  "$UI_LOG_FILE" > "$part"
if ! grep -q '^TestDriver: line ' "$part"; then
  ui_fail "$locale: the start's steps did not run"
  exit 1
fi
ui_check_language_start "$locale" "$part" || exit 1
