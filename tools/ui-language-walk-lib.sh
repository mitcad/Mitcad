#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The interface language walk (mitcad#1473; the language a parameter since
# German, mitcad#2653), shared by the walk of each language, a UI test of
# its own so that check-all runs the walks side by side rather than one
# after the other: tools/ui-language-walk-<code>-test.sh, one per language
# of app/translations/languages.txt but en (English's plural forms; each
# declares this file in its "check-all sources" lines, and
# tools/ui-language-test.sh fails while a language has none). Sourced after
# ui-test-lib.sh.
#
#   ui_language_walk CODE
#       MitCad started with --language CODE and MITCAD_LOG_UNTRANSLATED=1
#       runs tools/ui-scripts/language-walk.mitcad-ui (every menu filled,
#       the Browser's context menus, every command opened and closed again,
#       the sketch's and a drawing's commands), and the test fails on each
#       text of MitCad's it shows that no catalogue translated
#       ("Untranslated: <context>: <text>") or that was found only without
#       its context ("Fallback: ..."; docs/translations.md, "Contexts").
#       Qt's own texts that Qt's catalogue of the language lacks (its file
#       dialog's, its key names) are not MitCad's and are left out; the
#       labels of its file dialog that Qt's catalogue has must be in the
#       language (mitcad#1674; tools/ui-language-walk-log.sh). The test's
#       own time limit (check-all's UI_TIMEOUT) applies to the language; a
#       walk stopped by it keeps the application's log
#       (ui-language-walk-<code>.app.log).

ui_language_walk() {
  local code=$1 dir
  dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
  . "$dir/ui-language-walk-log.sh"
  trap 'ui_keep_log; exit 143' TERM
  export MITCAD_TEST_STEP_MS=100
  export MITCAD_LOG_UNTRANSLATED=1
  export MITCAD_TEST_INPUT=$dir/ui-scripts/language-walk.mitcad-ui

  ui_start_display
  ui_start_app --ui=qt --no-mcp "--language=$code"
  wait "$UI_RUNNER" || ui_fail "$code: the walk failed: $(grep -E 'TestDriver' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$code: the steps of language-walk"
  ui_check_language_walk "$code" "$UI_LOG" || ui_fail "$code: language walk checks failed"
  ui_finish "$code: UI language walk"
}
