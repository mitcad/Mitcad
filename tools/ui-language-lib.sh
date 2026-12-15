#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The interface languages' checks of the real UI (mitcad#1460, mitcad#1681),
# shared by tools/ui-language-test.sh (the default language, --language en
# over a stored Finnish preference, Finnish and the pseudo-language) and
# the test of each other language of app/translations/languages.txt,
# tools/ui-language-<code>-test.sh (mitcad#4802: one test of all of them
# grew from about 190 s to 450 s and more when twelve languages came in on
# 9.12.2026; as a test each, check-all spreads them over its hosts and each
# has its own time limit). Sourced after ui-test-lib.sh.
#
#   ui_language_run NAME SCRIPT [ARGUMENTS...]
#       One start of MitCad with the steps of
#       tools/ui-scripts/<SCRIPT>.mitcad-ui (labels, the command search and
#       a translated model message); the app ends with them. Its lines
#       start with "--- NAME", so that a run stopped by its time limit is
#       named in the log.
#   ui_language_floating CODE
#       When the language's script checks the layout (a "# Layouts: Docked
#       and Floating" line, mitcad#2779), the same script once more in the
#       Floating layout, with the toolbar's labels under the icons
#       (Floating's default, mitcad#1990): the other runs are Docked with
#       icons only (ui_start_app), where longer captions and labels have
#       more room.
#   ui_language_part CODE
#       A language's test: MitCad with --language CODE runs
#       language-<CODE>.mitcad-ui, then ui_language_floating CODE.

export MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_PREFERENCES_DONE=Escape # closes the Preferences dialog unchanged
UI_LANGUAGE_CONF=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf

ui_language_run() {
  local name=$1 script=$2 dir
  shift 2
  dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
  export MITCAD_TEST_INPUT=$dir/ui-scripts/$script.mitcad-ui
  [ -f "$MITCAD_TEST_INPUT" ] || ui_fail "$name: no language smoke-test script at $MITCAD_TEST_INPUT"
  echo "--- $name"
  ui_start_app --ui=qt --no-mcp "$@"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$name: the language driver timed out"
  wait "$UI_RUNNER" ||
    ui_fail "$name: the language driver failed: $(grep -E 'TestDriver|Language:' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: the steps of $script"
  grep -E '^Language: |^Preferences: language ' "$UI_LOG" | sed 's/^/     /'
}

ui_language_floating() {
  local code=$1 dir
  dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
  grep -q '^# Layouts: Docked and Floating' "$dir/ui-scripts/language-$code.mitcad-ui" 2> /dev/null || return 0
  mkdir -p "$(dirname "$UI_LANGUAGE_CONF")"
  printf '[appearance]\nribbonLabels=labels\n' > "$UI_LANGUAGE_CONF"
  ui_language_run "$code floating" "language-$code" "--language=$code" --chrome=floating
  echo "ok   $code floating: the same checks in the Floating layout, labels under the icons"
}

ui_language_part() {
  local code=$1
  ui_start_display
  # The scripts expect the language as --language chose it.
  export MITCAD_TEST_LANGUAGE_REASON=--language
  ui_language_run "$code" "language-$code" "--language=$code"
  echo "ok   $code: translated tabs, command search and model message"
  ui_language_floating "$code"
  ui_finish "$code: UI language test"
}
