#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ShortcutDialog.cpp app/framework/ShortcutClick.cpp app/MainWindowShortcuts.cpp
# check-all sources: app/framework/CommandRegistry.cpp app/framework/ShortcutSequenceWait.cpp app/framework/Ribbon.cpp
# check-all sources: app/framework/ShortcutSets.cpp app/MainWindowStart.cpp app/simulate/MainWindowSimulate.cpp
# check-all sources: app/framework/TestDriverChrome.cpp tools/cli tools/ui-scripts/keyboard-shortcuts-open.json
# check-all sources: tools/ui-scripts/keyboard-shortcuts-open.mitcad-ui tools/ui-scripts/keyboard-shortcuts-keys.mitcad-ui
# Keyboard Shortcuts open beside the work, the workspaces' keys and Fixed by
# its key from Design (mitcad#7828, GitHub mitcad/Mitcad#2076) through the
# real UI, in two starts on the same settings:
#   1. tools/ui-scripts/keyboard-shortcuts-open.mitcad-ui: tabs and
#      workspaces change under the open window; Ctrl-click on a button and on
#      a menu row opens it there; Apply, Cancel, a second design's window.
#   2. tools/ui-scripts/keyboard-shortcuts-keys.mitcad-ui: after the restart
#      each workspace by its key, with hidden tabs, a sketch, Render and
#      drawings; Fixed by one key and by a sequence.
# This run makes the first start Floating and the second Docked, the Docked
# pass (ui-keyboard-shortcuts-open-docked) the other way round.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-keyboard-shortcuts-open-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-keyboard-shortcuts-open.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/keyboard-shortcuts-open.json" --save "$work/shortcuts.mitcad" > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; ui_fail "mitcad-cli: the design"; exit 1; }
first=floating
second=docked
if [ "$UI_LAYOUT_PASS" = docked ]; then
  first=docked
  second=floating
fi
ui_start_display

run_script() { # the script's name, the layout
  echo "--- $1, $2"
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --no-native-dialogs "--chrome=$2" --open "$work/shortcuts.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the steps of $1 timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
}

run_script keyboard-shortcuts-open "$first"
ui_expect_log 'TestDriver: done' "$first: the window stays open, and opens at a command clicked with Ctrl"

run_script keyboard-shortcuts-keys "$second"
ui_expect_log 'TestDriver: done' "$second: the workspaces and Fixed by their keys"
ui_finish 'UI keyboard shortcuts open beside the work'
