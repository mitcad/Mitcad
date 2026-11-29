#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/translations app/framework/Language.cpp app/framework/CommandPanel.cpp
# check-all sources: app/framework/TestDriverWalk.cpp app/commands app/files/FileCommands.cpp
# check-all sources: tools/ui-scripts tools/ui-language-walk-log.sh
# Start the shared Qt UI in a language, assert representative labels and
# a translated model refusal, then walk the menus and panels in that language.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
if [ "$#" -ne 3 ]; then
  echo "usage: ui-macos-language-test.sh <app executable> <output> <locale>" >&2
  exit 2
fi
. "$here/ui-macos-lib.sh"
. "$here/ui-language-walk-log.sh"
ui_init "$1" "$2"
locale=$3
smoke="$here/ui-scripts/language-$locale.mitcad-ui"
case "$locale" in
  de|es|fi|fr|pt_BR) smoke="$here/ui-scripts/language-macos-$locale.mitcad-ui" ;;
  xx) smoke="$here/ui-scripts/language-pseudo.mitcad-ui" ;;
esac
if [ ! -f "$smoke" ]; then
  ui_fail "$locale: no language smoke-test script at $smoke"
  exit 1
fi

export MITCAD_TEST_STEP_MS=100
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
MITCAD_TEST_INPUT=$smoke ui_run_app smoke --ui=qt --no-native-dialogs --no-mcp --language="$locale"
ui_expect_log '^TestDriver: done' "$locale: the language smoke test finished"
[ "$UI_FAILURES" -eq 0 ] || exit 1

UI_TIMEOUT=1800
MITCAD_TEST_INPUT=$here/ui-scripts/language-walk.mitcad-ui MITCAD_LOG_UNTRANSLATED=1 MITCAD_TEST_LOG_URLS=1 \
  ui_run_app walk --ui=qt --no-native-dialogs --no-mcp --language="$locale"
ui_expect_log '^TestDriver: done' "$locale: the language walk finished"
[ "$UI_FAILURES" -eq 0 ] || exit 1
ui_check_language_walk "$locale" "$UI_LOG_FILE" || exit 1
