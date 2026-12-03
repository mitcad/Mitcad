#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandPanel.cpp app/framework/TestDriverWalk.cpp
# check-all sources: app/commands app/files/FileCommands.cpp tools/ui-scripts/command-walk.mitcad-ui
# check-all sources: app/framework/Language.cpp tools/translations/check-lookups.py
# The command walk (mitcad#1473; a command smoke test since mitcad#2793, in
# place of the language walks): MitCad started as the UI tests start it, in
# English and without the log of untranslated texts, runs
# tools/ui-scripts/command-walk.mitcad-ui (every menu filled, the Browser's
# context menus, every command opened and closed again, the sketch's and a
# drawing's commands). It fails on a command that crashes MitCad, leaves
# something open or cannot be closed (the walk steps,
# app/framework/TestDriverWalk.cpp), and when the steps do not reach their
# end. The interface languages have their start tests
# (tools/ui-language-start-<code>-test.sh, docs/translations.md).
#
# It records every translation lookup MitCad makes (mitcad#2755,
# MITCAD_RECORD_LOOKUPS): the list, sorted, is written beside the log
# (<log>.lookups.tsv; with MITCAD_UI_LOG_DIR, ui-command-walk.lookups.tsv
# there too) and refreshes app/translations/lookups.tsv
# (tools/translations/check-lookups.py --refresh), which the ctest
# repo.translation-lookups checks every catalogue against; the walk fails
# when the list changed (a text looked up that it did not have, or a listed
# text gone from the catalogues), the list written
# to be committed (docs/translations.md, "The lookup check"). Under
# check-all (MITCAD_UI_LOG_DIR, mitcad#3036) a changed list does not fail
# the walk: the refresh's lines go to ui-command-walk.lookups-changed there,
# and check-all names the written list in a row of its own.
#
# Runs headless on Xvfb (see ui-test-lib.sh); check-all's UI_TIMEOUT is its
# time limit, and a walk stopped by it keeps the application's log.
# Usage: tools/ui-command-walk-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
trap 'ui_keep_log; exit 143' TERM
export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/command-walk.mitcad-ui
# In the test's own data folder, which the cleanup removes; the sorted list
# is kept beside the log.
export MITCAD_RECORD_LOOKUPS=$UI_DATA/lookups-recorded.tsv

ui_start_display
ui_start_app --ui=qt --no-mcp
wait "$UI_RUNNER" || ui_fail "the command walk failed: $(grep -E 'TestDriver' "$UI_LOG" | tail -8)"
UI_RUNNER=""
ui_expect_log 'TestDriver: done' "the steps of command-walk"
grep -qE '^Walk: [1-9][0-9]* commands$' "$UI_LOG" || ui_fail "no command was walked"
grep -E '^Walk: [0-9]+ (menus|rows|commands)$' "$UI_LOG" | sed 's/^/     /'
echo "ok   every command opened and closed again"

# The translation lookups (mitcad#2755).
[ -s "$MITCAD_RECORD_LOOKUPS" ] || ui_fail "the walk recorded no translation lookup ($MITCAD_RECORD_LOOKUPS)"
lookups=${UI_LOG%.log}.lookups.tsv
LC_ALL=C sort -u "$MITCAD_RECORD_LOOKUPS" > "$lookups"
if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
  cp -f "$lookups" "$MITCAD_UI_LOG_DIR/ui-command-walk.lookups.tsv"
fi
echo "     $(wc -l < "$lookups") translation lookups recorded: $lookups"
refresh=$UI_DATA/lookups-refresh.txt
python3 -I "$here/translations/check-lookups.py" "$here/../app/translations" --refresh "$lookups" > "$refresh" 2>&1
refreshed=$?
sed 's/^/     /' "$refresh"
case $refreshed in
  0) echo "ok   app/translations/lookups.tsv is the list of this walk's lookups" ;;
  3)
    # The list changed and is written (check-lookups.py's LIST_CHANGED). It
    # fails the walk, unless check-all runs it (MITCAD_UI_LOG_DIR, which
    # every check-all hands its UI tests, also one pinned before this rule;
    # mitcad#3036): the walk then passes and leaves the refresh's lines in
    # ui-command-walk.lookups-changed there, and check-all names the written
    # list in a row of its own, instead of running this walk again only to
    # find the list it wrote unchanged.
    if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
      cp -f "$refresh" "$MITCAD_UI_LOG_DIR/ui-command-walk.lookups-changed"
      echo "note app/translations/lookups.tsv changed with this walk's lookups: the list is written, commit it" \
        "(handed to the check)"
    else
      ui_fail "app/translations/lookups.tsv changed with this walk's lookups: the list is written, commit it"
    fi
    ;;
  *) ui_fail "the translation lookups could not be refreshed: $(tail -n 1 "$refresh")" ;;
esac

ui_finish 'UI command walk test'
