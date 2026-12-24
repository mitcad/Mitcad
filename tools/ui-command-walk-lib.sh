#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# The command walk (mitcad#1473; a command smoke test since mitcad#2793, in
# place of the language walks), shared by the whole walk
# (tools/ui-command-walk.sh) and its parts, each a UI test of check-all's
# (tools/ui-command-walk-<part>-test.sh, mitcad#4802: in one piece the walk
# grew to 500 s and more, and with each command; in parts check-all spreads
# it over its hosts and each part has its own time limit). Sourced after
# ui-test-lib.sh.
#
#   ui_command_walk PART
#       MitCad started as the UI tests start it, in English and without the
#       log of untranslated texts, runs tools/ui-scripts/command-walk.mitcad-ui
#       (every menu filled, the Browser's context menus, every command
#       opened and closed again, the sketch's and a drawing's commands):
#       with PART "all" the whole script, as Windows and macOS run it; with
#       another PART the script's sections that name it or "all"
#       (ui_command_walk_steps). It fails on a command that crashes MitCad,
#       leaves something open or cannot be closed (the walk steps,
#       app/framework/TestDriverWalk.cpp), when the steps do not reach their
#       end, when nothing was walked, and when the script's sections and
#       the parts' tests disagree (ui_command_walk_parts). Each part also
#       fails when a command's icon key has no SVG in app/icons (the start
#       logs "Command <id> has no icon '<key>'", mitcad#5940). Only the part
#       "menus" (tools/ui-command-walk-menus-test.sh, the shortest) names
#       app/icons on its "# check-all sources:" lines (mitcad#5952), so a
#       scoped check of a change to app/icons alone runs that part and with
#       it this check; one part is enough, as every part checks every
#       command's icon.
#
# It records every translation lookup MitCad makes (mitcad#2755,
# MITCAD_RECORD_LOOKUPS): the list, sorted, is written beside the log
# (<log>.lookups.tsv). The whole walk refreshes app/translations/lookups.tsv
# with it (tools/translations/check-lookups.py --refresh), which the ctest
# repo.translation-lookups checks every catalogue against; it fails when
# the list changed (a text looked up that it did not have, or a listed text
# gone from the catalogues), the list written to be committed
# (docs/translations.md, "The lookup check"); with MITCAD_UI_LOG_DIR (under
# check-all, mitcad#3036) a changed list does not fail it: the refresh's
# lines go to ui-command-walk.lookups-changed there. A part's lookups are
# only some of the walk's: it writes its list, with MITCAD_UI_LOG_DIR also
# as ui-command-walk-<part>.lookups.tsv there, and check-all refreshes the
# list from all the parts' lists once every part has passed
# (walk_lookups in tools/check-all.sh).
#
# A walk stopped by its time limit keeps the application's log.

# ui_command_walk_steps PART SCRIPT: the lines of the walk script for a part:
# those before its first "# part:" line, and those of each section whose
# "# part:" line names the part or "all".
ui_command_walk_steps() {
  awk -v part="$1" '
    BEGIN { on = 1 }
    /^# part: / {
      on = 0
      n = split(substr($0, 9), names, /[ ,]+/)
      for (i = 1; i <= n; i++) if (names[i] == part || names[i] == "all") on = 1
    }
    on { print }
  ' "$2"
}

# ui_command_walk_parts SCRIPT DIR: fails unless the parts the script's
# "# part:" lines name and the parts' tests (DIR/ui-command-walk-<part>-test.sh)
# are the same, so that no section is left out of check-all's walk and no
# part walks nothing.
ui_command_walk_parts() {
  local named tested
  named=$(sed -n 's/^# part: *//p' "$1" | tr ' ,' '\n\n' | grep -v '^all$' | grep -v '^$' | LC_ALL=C sort -u)
  tested=$(for test in "$2"/ui-command-walk-*-test.sh; do
    [ -f "$test" ] || continue
    test=${test##*/ui-command-walk-}
    echo "${test%-test.sh}"
  done | LC_ALL=C sort -u)
  [ -n "$named" ] || ui_fail "the walk script names no part (\"# part:\" lines): $1"
  [ "$named" = "$tested" ] ||
    ui_fail "the walk script's parts ($(paste -sd' ' <<< "$named")) are not those with a test tools/ui-command-walk-<part>-test.sh ($(paste -sd' ' <<< "$tested"))"
}

ui_command_walk() {
  local part=$1 dir script lookups refresh refreshed
  dir=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
  script=$dir/ui-scripts/command-walk.mitcad-ui
  trap 'ui_keep_log; exit 143' TERM
  # A tick of 20 ms (mitcad#5989; it was 100 ms, a tenth of a second on each
  # of the walk's thousands of waits and twice that on each command): the
  # walk's closing still gives what it closed and each Esc its 100 ms
  # (kWalkAfterCloseMs) and a command its 400 ms to show what it opens
  # (kWalkSettleMs, app/framework/TestDriverWalk.cpp), at any tick; one that
  # has reacted is closed after 150 ms once the log is quiet for 100 ms
  # (kWalkShownMs, kWalkQuietMs; mitcad#5989).
  export MITCAD_TEST_STEP_MS=20
  # No multisampling (mitcad#6235): the walk looks at no pixel of the view,
  # and its 400 frames at four samples on the software renderer took 42 of
  # the part model's 97 s. By the preference (Display, Anti-aliasing), not
  # by MITCAD_VIEWPORT_AA, with which Preferences shows another text: the
  # recorded translation lookups stay the same.
  mkdir -p "$UI_CONFIG/Mitcad"
  printf '\n[view]\nviewportAntialiasing=off\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
  # In the test's own data folder, which the cleanup removes; the sorted list
  # is kept beside the log.
  export MITCAD_RECORD_LOOKUPS=$UI_DATA/lookups-recorded.tsv
  ui_command_walk_parts "$script" "$dir"
  if [ "$part" = all ]; then
    export MITCAD_TEST_INPUT=$script
  else
    export MITCAD_TEST_INPUT=$UI_DATA/command-walk-$part.mitcad-ui
    ui_command_walk_steps "$part" "$script" > "$MITCAD_TEST_INPUT"
    grep -qE '^walk-' "$MITCAD_TEST_INPUT" || ui_fail "the walk script has no walk step for the part $part"
    echo "--- the command walk's part $part: $(grep -E '^walk-' "$MITCAD_TEST_INPUT" | tr '\n' ';' | sed 's/;$//; s/;/; /g')"
  fi

  ui_start_display
  ui_start_app --ui=qt --no-mcp
  wait "$UI_RUNNER" || ui_fail "the command walk ($part) failed: $(grep -E 'TestDriver' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the steps of command-walk ($part)"
  if [ "$part" = all ]; then
    grep -qE '^Walk: [1-9][0-9]* commands$' "$UI_LOG" || ui_fail "no command was walked"
  else
    grep -qE '^Walk: [1-9][0-9]* (menus|rows|commands)$' "$UI_LOG" || ui_fail "the part $part walked nothing"
  fi
  grep -E '^Walk: [0-9]+ (menus|rows|commands)$' "$UI_LOG" | sed 's/^/     /'
  echo "ok   every command of the part $part opened and closed again"

  # Every command's icon (mitcad#5940): the start makes an action of every
  # command definition (CommandRegistry::createActions), which logs a key
  # without its SVG in app/icons; that line alone left a command shown
  # without an icon unnoticed.
  local missing
  missing=$(grep -oE "Command [^ ]+ has no icon '[^']*'" "$UI_LOG" | LC_ALL=C sort -u)
  if [ -n "$missing" ]; then
    ui_fail "a command's icon key has no SVG in app/icons (docs/ui-reference/icons.md): $(paste -sd';' <<< "$missing" | sed 's/;/; /g')"
  fi
  echo "ok   every command's icon key has its SVG in app/icons"

  # The translation lookups (mitcad#2755).
  [ -s "$MITCAD_RECORD_LOOKUPS" ] || ui_fail "the walk recorded no translation lookup ($MITCAD_RECORD_LOOKUPS)"
  lookups=${UI_LOG%.log}.lookups.tsv
  LC_ALL=C sort -u "$MITCAD_RECORD_LOOKUPS" > "$lookups"
  echo "     $(wc -l < "$lookups") translation lookups recorded: $lookups"
  if [ "$part" != all ]; then
    # Some of the walk's lookups: check-all refreshes the list from all the
    # parts' (walk_lookups); by hand, tools/ui-command-walk.sh does.
    if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
      cp -f "$lookups" "$MITCAD_UI_LOG_DIR/ui-command-walk-$part.lookups.tsv"
      echo "ok   the part's lookups handed to the check, which refreshes app/translations/lookups.tsv from all the parts'"
    else
      echo "note a part's lookups only: tools/ui-command-walk.sh refreshes app/translations/lookups.tsv"
    fi
    ui_finish "UI command walk test ($part)"
    return
  fi
  if [ -n "${MITCAD_UI_LOG_DIR:-}" ]; then
    cp -f "$lookups" "$MITCAD_UI_LOG_DIR/ui-command-walk.lookups.tsv"
  fi
  refresh=$UI_DATA/lookups-refresh.txt
  python3 -I "$dir/translations/check-lookups.py" "$dir/../app/translations" --refresh "$lookups" > "$refresh" 2>&1
  refreshed=$?
  sed 's/^/     /' "$refresh"
  case $refreshed in
    0) echo "ok   app/translations/lookups.tsv is the list of this walk's lookups" ;;
    3)
      # The list changed and is written (check-lookups.py's LIST_CHANGED). It
      # fails the walk, unless check-all runs it (MITCAD_UI_LOG_DIR,
      # mitcad#3036): the walk then passes and leaves the refresh's lines in
      # ui-command-walk.lookups-changed there, and check-all names the
      # written list in a row of its own.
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
}
