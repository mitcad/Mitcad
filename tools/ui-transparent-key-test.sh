#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserController.cpp app/MainWindowVisibility.cpp app/MainWindow.cpp
# check-all sources: app/framework/ShortcutDialog.cpp app/framework/CommandRegistry.cpp
# check-all sources: app/framework/TestDriver.cpp app/framework/TestDriverPicks.cpp tools/cli
# check-all sources: tools/ui-scripts/transparent-key.mitcad-ui tools/ui-scripts/transparent-key-restart.mitcad-ui
# check-all sources: tools/ui-scripts/transparent-key.json
# Transparent by a key (mitcad#7412) through the real UI, on a design that
# mitcad-cli makes (tools/ui-scripts/transparent-key.json), with Ctrl+T saved
# for Invert Visibility from before Transparent had a key, in two starts:
#   1. Floating (tools/ui-scripts/transparent-key.mitcad-ui): that key stays
#      Invert Visibility's until it is cleared; then Ctrl+T makes the bodies
#      and components selected in the Browser and in the view transparent,
#      and opaque when all of them are, one undo step each; without one of
#      them selected nothing changes; F8 given instead.
#   2. Docked (tools/ui-scripts/transparent-key-restart.mitcad-ui): F8 still
#      works after a restart; cleared, no key does.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-transparent-key-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-transparent-key.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/transparent-key.json" --save "$work/key.mitcad" || exit 1
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
printf '[shortcuts]\nview.invert_visibility=Ctrl+T\n' > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
ui_start_display

run_script() { # the script's name, the layout
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp "--chrome=$2" --open "$work/key.mitcad"
  for _ in $(seq 1 450); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the steps of $1 timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
}

run_script transparent-key floating
ui_expect_log 'Transparent: Body2, Part:1' 'Ctrl+T on a body and a component selected in the Browser'
ui_expect_log 'Transparent: Body1' 'Ctrl+T on a face, an edge and a vertex selected in the view'
ui_expect_log 'TestDriver: done' 'the earlier key, the selections, Undo and another key'

run_script transparent-key-restart docked
ui_expect_log 'Transparent: Part:1' 'the key given is kept over a restart'
ui_expect_log 'TestDriver: done' 'and cleared it does nothing'
ui_finish 'UI Transparent key'
