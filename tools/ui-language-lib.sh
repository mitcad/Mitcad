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
#       In a test's Docked run (ui-language-<CODE>-docked, mitcad#5991),
#       when the language's script checks the layout (a "# Layouts: Docked
#       and Floating" line, mitcad#2779), the same script once more in the
#       Floating layout, with the toolbar's labels under the icons
#       (Floating's default, mitcad#1990): the Docked run's other runs are
#       Docked with icons only (ui_start_app), where longer captions and
#       labels have more room. The test's own run is Floating already.
#   ui_language_part CODE
#       A language's test: MitCad with --language CODE runs
#       language-<CODE>.mitcad-ui, then ui_language_floating CODE.
#       tools/ui-docked-split.py gives each such test its Docked run. A
#       script marked "# Layouts: Floating" (mitcad#5990) checks only what
#       the language's texts decide (the tabs' captions, the command search,
#       the language choice, a model message): one start, in the Floating
#       layout with the labels under the icons (the default layout, where
#       captions have the least room), in place of two starts of the same
#       steps; such a test has no Docked run (a Docked run of it, as
#       UI_LAYOUT_PASS=docked asks, passes at once). The first start also
#       makes the language's start checks (ui_language_start_run).
#   ui_language_start_run NAME CODE SCRIPT [ARGUMENTS...]
#       The language's start checks (mitcad#6038, in place of a start
#       test of its own, mitcad#2793, which started MitCad once more only
#       for them; removed in mitcad#6092): the
#       start ui_language_run NAME makes with --language CODE runs
#       tools/ui-scripts/language-start.mitcad-ui first (every menu of the
#       window filled as when it opens, Qt's own file dialog opened and
#       closed again) and SCRIPT's steps after it, with
#       MITCAD_LOG_UNTRANSLATED=1. The application's log up to SCRIPT's
#       first step (its start, the menus and the file dialog) is checked
#       as the start test checked it (ui_check_language_start,
#       tools/ui-language-start-log.sh): MitCad started in the language,
#       Qt's catalogue of the language loaded, no text of MitCad's the
#       menus show untranslated or found only without its context (notes
#       with MITCAD_UNTRANSLATED_ALLOWED=1, an integration branch's
#       bundle), Qt's file dialog's labels translated.
#
# The driver's steps begin once ui_start_app is done (mitcad#6852): the app
# starts its driver by itself, while ui_start_app still waits for an idle
# app to give the main window the keyboard (xdotool windowfocus). That came
# in the middle of the steps, now and then while the Import dialog was open:
# the dialog lost the keyboard for good, and the command search opened after
# it closed again at once. So ui_language_run gives the driver a copy of the
# script whose first line, the SPDX comment, is a wait for a file made after
# ui_start_app; the other lines keep their numbers.
#
# The driver's pacing (mitcad#5990): a 10 ms tick and a 60 ms settle after
# an input in place of the 100 ms tick and the 250 ms settle these runs had
# (the chat test's pacing, mitcad#5330, is 10 and 50): the steps wait for
# the app's own signals (wait-idle, wait-log, expects).

export MITCAD_TEST_STEP_MS=10
export MITCAD_TEST_SETTLE_MS=60
export MITCAD_TEST_PREFERENCES_DONE=Escape # closes the Preferences dialog unchanged
# These runs read texts, never the view's pixels: the view at half its width
# and height, which OCCT also draws without samples (mitcad#7633). Not by
# UI_VIEW_SAMPLES=half, whose MITCAD_VIEWPORT_AA shows another text in
# Preferences. A MITCAD_VIEWPORT_AA from outside keeps the view's size.
[ -z "${UI_SAMPLES:-}" ] || export MITCAD_VIEWPORT_SCALE=${MITCAD_VIEWPORT_SCALE:-0.5}
UI_LANGUAGE_CONF=$XDG_CONFIG_HOME/Mitcad/Mitcad.conf
UI_LANGUAGE_RUNS=0

ui_language_run() {
  local name=$1 script=$2 dir source run
  shift 2
  dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
  # A script by its name in tools/ui-scripts/, or a file by its path (the
  # steps ui_language_start_run puts together).
  case $script in
  */*) source=$script ;;
  *) source=$dir/ui-scripts/$script.mitcad-ui ;;
  esac
  [ -f "$source" ] || ui_fail "$name: no language smoke-test script at $source"
  head -n 1 "$source" | grep -q '^#' || ui_fail "$name: the first line of $source is not a comment"
  # A folder for each run: the script's copy under its own name, which the
  # log's slow steps say, and the file the driver waits for.
  UI_LANGUAGE_RUNS=$((UI_LANGUAGE_RUNS + 1))
  run=$UI_CACHE/language-run-$UI_LANGUAGE_RUNS
  mkdir -p "$run"
  export MITCAD_TEST_INPUT=$run/${source##*/}
  { echo "expect-file '$run/started' 90" && tail -n +2 "$source"; } > "$MITCAD_TEST_INPUT" ||
    ui_fail "$name: the steps of $source could not be written to $MITCAD_TEST_INPUT"
  echo "--- $name"
  ui_start_app --ui=qt --no-mcp "$@"
  : > "$run/started"
  for _ in $(seq 1 2400); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.05
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "$name: the language driver timed out"
  wait "$UI_RUNNER" ||
    ui_fail "$name: the language driver failed: $(grep -E 'TestDriver|Language:' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "$name: the steps of ${script##*/}"
  grep -E '^Language: |^Preferences: language ' "$UI_LOG" | sed 's/^/     /'
}

ui_language_start_run() {
  local name=$1 code=$2 script=$3 dir start steps last part
  shift 3
  dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
  . "$dir/ui-language-start-log.sh"
  start=$dir/ui-scripts/language-start.mitcad-ui
  [ -f "$dir/ui-scripts/$script.mitcad-ui" ] ||
    ui_fail "$name: no language smoke-test script at $dir/ui-scripts/$script.mitcad-ui"
  steps=$UI_CACHE/$script-with-start.mitcad-ui
  part=$UI_CACHE/$script-start.log
  { cat "$start" && echo && cat "$dir/ui-scripts/$script.mitcad-ui"; } > "$steps" ||
    ui_fail "$name: the start's steps and $script's could not be put together in $steps"
  # The driver logs each step as "TestDriver: line <n>: ..."; the lines of
  # the language's own script come after the start's and the empty line.
  last=$(($(wc -l < "$start") + 1))
  export MITCAD_LOG_UNTRANSLATED=1
  ui_language_run "$name" "$steps" "$@"
  unset MITCAD_LOG_UNTRANSLATED
  awk -v last="$last" '/^TestDriver: line [0-9]+: / { split($3, at, ":"); if (at[1] + 0 > last) exit } { print }' \
    "$UI_LOG" > "$part"
  grep -q '^TestDriver: line ' "$part" || ui_fail "$code: the start's steps did not run"
  ui_check_language_start "$code" "$part" || ui_fail "$code: language start checks failed"
}

ui_language_floating() {
  local code=$1 dir
  dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
  [ "$UI_LAYOUT_PASS" = docked ] || return 0
  grep -q '^# Layouts: Docked and Floating' "$dir/ui-scripts/language-$code.mitcad-ui" 2> /dev/null || return 0
  mkdir -p "$(dirname "$UI_LANGUAGE_CONF")"
  printf '[appearance]\nribbonLabels=labels\n' > "$UI_LANGUAGE_CONF"
  ui_language_run "$code floating" "language-$code" "--language=$code" --chrome=floating
  echo "ok   $code floating: the same checks in the Floating layout, labels under the icons"
}

ui_language_part() {
  local code=$1 floating_only=0
  grep -q '^# Layouts: Floating$' "$(dirname "${BASH_SOURCE[0]}")/ui-scripts/language-$code.mitcad-ui" 2> /dev/null &&
    floating_only=1
  if [ "$floating_only" = 1 ] && [ "$UI_LAYOUT_PASS" = docked ]; then
    echo "skipped: $code: the language's script runs in the Floating layout only (mitcad#5990): no Docked run"
    exit 0
  fi
  ui_start_display
  # The scripts expect the language as --language chose it.
  export MITCAD_TEST_LANGUAGE_REASON=--language
  if [ "$floating_only" = 1 ]; then
    mkdir -p "$(dirname "$UI_LANGUAGE_CONF")"
    printf '[appearance]\nribbonLabels=labels\n' > "$UI_LANGUAGE_CONF"
    ui_language_start_run "$code" "$code" "language-$code" "--language=$code" --chrome=floating
    echo "ok   $code: translated tabs, command search and model message, in the Floating layout with labels under the icons"
    ui_finish "$code: UI language test"
    return
  fi
  ui_language_start_run "$code" "$code" "language-$code" "--language=$code"
  echo "ok   $code: translated tabs, command search and model message"
  ui_language_floating "$code"
  ui_finish "$code: UI language test"
}
