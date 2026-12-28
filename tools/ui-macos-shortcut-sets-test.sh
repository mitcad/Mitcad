#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ShortcutSets.cpp app/framework/ShortcutSetNameDialog.cpp
# check-all sources: app/framework/ShortcutDialog.cpp app/framework/CommandRegistry.cpp app/view/ShortcutOverview.cpp
# check-all sources: app/view/ViewController.cpp tools/cli tools/ui-scripts/shortcut-sequences.json
# check-all sources: tools/ui-scripts/shortcut-sets.mitcad-ui tools/ui-scripts/shortcut-sets-restart.mitcad-ui
# Named sets of keyboard shortcuts (mitcad#7316, GitHub mitcad/Mitcad#2006)
# in the Qt frontend on macOS, as tools/ui-shortcut-sets-test.sh on Linux,
# with the text at 150 % and a key saved from before there were sets: the
# shared steps tools/ui-scripts/shortcut-sets.mitcad-ui in the Floating
# layout, then tools/ui-scripts/shortcut-sets-restart.mitcad-ui in the
# Docked one on the same settings.
# Usage: tools/ui-macos-shortcut-sets-test.sh <app> <mitcad-cli> <output>
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
# shellcheck source=tools/ui-macos-lib.sh
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-shortcut-sets-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=100
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
design=$MITCAD_TEST_WORK/sets.mitcad
"$cli" run "$here/ui-scripts/shortcut-sequences.json" --save "$design" > "$UI_OUT/setup.log" 2>&1 ||
  { cat "$UI_OUT/setup.log"; echo 'FAIL: mitcad-cli run shortcut-sequences.json' >&2; exit 1; }
# Shift+C for Chamfer, as Keyboard Shortcuts saved it before there were sets.
mkdir -p "$MITCAD_SETTINGS_DIR/mitcad.org"
printf '[shortcuts]\nsolid.chamfer=Shift+C\n[appearance]\ntextSize=150\n' > "$MITCAD_SETTINGS_DIR/mitcad.org/Mitcad.ini"
MITCAD_TEST_INPUT=$here/ui-scripts/shortcut-sets.mitcad-ui \
  ui_run_app shortcut-sets --ui=qt --chrome=floating --no-recovery --no-mcp --no-native-dialogs --open "$design"
ui_expect_log '^Keyboard Shortcuts set: Custom$' 'the keys saved before there were sets are the set Custom'
ui_expect_log '^Shortcut set name: taken$' 'a name that is taken is refused'
ui_expect_log '^Keyboard Shortcuts set in use: MitCad Default$' 'MitCad Default put to use'
ui_expect_log '^Keyboard Shortcuts set in use: Travel$' 'Travel put to use'
ui_expect_log '^Keyboard Shortcuts set in use: Desk$' 'Desk put to use'
ui_expect_log '^TestDriver: done' 'the keys and the overview follow each set'
ui_expect_no_log 'TestDriver: FAIL' 'no failed shortcut set assertion'
MITCAD_TEST_INPUT=$here/ui-scripts/shortcut-sets-restart.mitcad-ui \
  ui_run_app shortcut-sets-restart --ui=qt --chrome=docked --no-recovery --no-mcp --no-native-dialogs --open "$design"
ui_expect_log '^Keyboard Shortcuts set: Desk$' 'Desk is in use after a restart'
ui_expect_log '^Keyboard Shortcuts Save As cancelled$' 'MitCad Default is not changed'
ui_expect_log '^TestDriver: done' 'Cancel leaves the keys and the sets'
ui_expect_no_log 'TestDriver: FAIL' 'no failed assertion after the restart'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt shortcut sets'
