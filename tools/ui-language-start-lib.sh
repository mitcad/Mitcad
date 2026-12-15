#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# An interface language's start test (mitcad#2793, in place of the language
# walks of mitcad#1473 and mitcad#2653), shared by the start test of each
# language, a UI test of its own so that check-all runs them side by side:
# tools/ui-language-start-<code>-test.sh, one per language of
# app/translations/languages.txt but en (English's plural forms; each
# declares this file in its "check-all sources" lines, and
# tools/ui-language-test.sh fails while a language has none). Sourced after
# ui-test-lib.sh. The commands are walked once, in English
# (tools/ui-command-walk.sh); the languages' texts are checked without
# a run by the lookup check (mitcad#2755; docs/translations.md, "The lookup
# check").
#
#   ui_language_start CODE
#       MitCad started with --language CODE and MITCAD_LOG_UNTRANSLATED=1
#       runs tools/ui-scripts/language-start.mitcad-ui (every menu of the
#       window filled, Qt's file dialog opened and closed again; about 20 s),
#       and the test fails when MitCad did not start in the language, on
#       each text of MitCad's the menus show that no catalogue translated
#       ("Untranslated: <context>: <text>") or that was found only without
#       its context ("Fallback: ..."; docs/translations.md, "Contexts"),
#       when Qt's own catalogue of the language (qtbase_<code>.qm) was not
#       loaded, and on the labels of Qt's file dialog in English
#       (mitcad#1674; tools/ui-language-start-log.sh). Qt's own texts that
#       Qt's catalogue lacks (its key names) are not MitCad's and are left
#       out. With MITCAD_UNTRANSLATED_ALLOWED=1 (a bundle of an integration
#       branch, one other than dev and main, which carries untranslated texts
#       until its merge into dev; mitcad#1335) MitCad's "Untranslated:" and
#       "Fallback:" lines are notes, not failures; Qt's texts fail as
#       before. A test stopped by its time limit (check-all's UI_TIMEOUT)
#       keeps the application's log (ui-language-start-<code>.app.log).

ui_language_start() {
  local code=$1 dir
  dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
  . "$dir/ui-language-start-log.sh"
  trap 'ui_keep_log; exit 143' TERM
  export MITCAD_TEST_STEP_MS=100
  export MITCAD_LOG_UNTRANSLATED=1
  export MITCAD_TEST_INPUT=$dir/ui-scripts/language-start.mitcad-ui

  ui_start_display
  ui_start_app --ui=qt --no-mcp "--language=$code"
  wait "$UI_RUNNER" || ui_fail "$code: the start test failed: $(grep -E 'TestDriver' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$code: the steps of language-start"
  ui_check_language_start "$code" "$UI_LOG" || ui_fail "$code: language start checks failed"
  ui_finish "$code: UI language start test"
}
