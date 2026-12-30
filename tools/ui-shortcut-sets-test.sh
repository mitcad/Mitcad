#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ShortcutSets.cpp app/framework/ShortcutSetNameDialog.cpp
# check-all sources: app/framework/ShortcutDialog.cpp app/framework/CommandRegistry.cpp app/view/ShortcutOverview.cpp
# check-all sources: app/view/ViewController.cpp tools/cli tools/ui-scripts/shortcut-sequences.json
# check-all sources: tools/ui-scripts/shortcut-sets.mitcad-ui tools/ui-scripts/shortcut-sets-restart.mitcad-ui
# Named sets of keyboard shortcuts (mitcad#7316, GitHub mitcad/Mitcad#2006)
# through the real UI, with the text at 150 % and a key saved from before
# there were sets, in two starts:
#   1. Floating (tools/ui-scripts/shortcut-sets.mitcad-ui): that key is the
#      set Custom; with the keyboard alone the sets Desk (G, L for Keyboard
#      and Mouse Overview, Extrude's E cleared) and Travel (F7) are made;
#      Desk, MitCad Default, Travel and Desk again are put to use, and the
#      keys and the overview follow at once.
#   2. Docked (tools/ui-scripts/shortcut-sets-restart.mitcad-ui): Desk is
#      still in use; Travel changed and cancelled changes nothing; a key
#      given in MitCad Default asks for a set's name.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-shortcut-sets-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-shortcut-sets.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/shortcut-sequences.json" --save "$work/sets.mitcad" || exit 1
# Shift+C for Chamfer, as Keyboard Shortcuts saved it before there were sets.
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
printf '[shortcuts]\nsolid.chamfer=Shift+C\n[appearance]\ntextSize=150\n' > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
ui_start_display

run_script() { # the script's name, the layout
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp "--chrome=$2" --open "$work/sets.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the steps of $1 timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
}

run_script shortcut-sets floating
ui_expect_log 'Keyboard Shortcuts set: Custom' 'the keys saved before there were sets are the set Custom'
ui_expect_log 'Shortcut set name: taken' 'a name that is taken is refused'
ui_expect_log 'Keyboard Shortcuts set in use: MitCad Default' 'MitCad Default put to use'
ui_expect_log 'Keyboard Shortcuts set in use: Travel' 'Travel put to use'
ui_expect_log 'Keyboard Shortcuts set in use: Desk' 'Desk put to use'
ui_expect_log 'TestDriver: done' 'the keys and the overview follow each set'

run_script shortcut-sets-restart docked
ui_expect_log 'Keyboard Shortcuts set: Desk' 'Desk is in use after a restart'
ui_expect_log 'Keyboard Shortcuts Save As cancelled' 'MitCad Default is not changed'
ui_expect_log 'TestDriver: done' 'Cancel leaves the keys and the sets'
ui_finish 'UI shortcut sets'
