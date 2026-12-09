#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/TestDriverWalk.cpp
# check-all sources: app/commands app/files/FileCommands.cpp tools/ui-scripts/command-walk.mitcad-ui
# The command walk in the shared Qt UI on macOS (mitcad#1473; a command smoke
# test since mitcad#2793, in place of the language walks): the menus, the
# Browser's rows and every command opened and closed again, in English
# without the log of untranslated texts. It fails on a command that crashes
# MitCad, leaves something open or cannot be closed. The shared script is
# also run by tools/ui-command-walk-test.sh on Linux. Every translation
# lookup MitCad makes is recorded (mitcad#2755, MITCAD_RECORD_LOOKUPS) and
# written, sorted, to lookups.tsv beside the walk's log; the list the lookup
# check reads, app/translations/lookups.tsv, is the Linux walk's
# (docs/translations.md, "The lookup check").
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
if [ "$#" -ne 2 ]; then
  echo "usage: ui-macos-command-walk-test.sh <app executable> <output>" >&2
  exit 2
fi
. "$here/ui-macos-lib.sh"
ui_init "$1" "$2"
ui_fixture_documents

export MITCAD_TEST_STEP_MS=100
UI_TIMEOUT=1800
recorded=$UI_OUT/lookups-recorded.tsv
: > "$recorded"
MITCAD_RECORD_LOOKUPS=$recorded MITCAD_TEST_INPUT=$here/ui-scripts/command-walk.mitcad-ui MITCAD_TEST_LOG_URLS=1 \
  ui_run_app walk --ui=qt --no-native-dialogs --no-mcp
ui_expect_log '^TestDriver: done' "the command walk finished"
[ "$UI_FAILURES" -eq 0 ] || exit 1
if ! grep -qE '^Walk: [1-9][0-9]* commands$' "$UI_LOG_FILE"; then
  echo "FAIL: no command was walked" >&2
  exit 1
fi
grep -E '^Walk: [0-9]+ (menus|rows|commands)$' "$UI_LOG_FILE" | sed 's/^/     /'
echo "ok   every command opened and closed again"

# The translation lookups (mitcad#2755), sorted as the Linux walk sorts them.
if [ ! -s "$recorded" ]; then
  echo "FAIL: the walk recorded no translation lookup ($recorded)" >&2
  exit 1
fi
LC_ALL=C sort -u "$recorded" > "$UI_OUT/lookups.tsv"
echo "     $(wc -l < "$UI_OUT/lookups.tsv") translation lookups recorded: $UI_OUT/lookups.tsv"
