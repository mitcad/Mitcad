#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/ShortcutBindings.hpp app/framework/ShortcutSequenceWait.cpp
# check-all sources: app/framework/ShortcutDialog.cpp app/framework/CommandRegistry.cpp tools/cli
# check-all sources: tools/ui-scripts/shortcut-one-key-start.mitcad-ui tools/ui-scripts/shortcut-one-key-start.json
# check-all sources: tools/ui-scripts/shortcut-one-key-start-pause.mitcad-ui app/drawings/MainWindowDrawings.cpp
# One key that starts two-key shortcuts (mitcad#6711, GitHub
# mitcad/Mitcad#1935) through the real UI, on a design that mitcad-cli
# makes, in two starts with D, F for Fillet, D, C for Chamfer and D, S for
# Shell saved:
#   1. As reported, D the drawing's Dimension by default
#      (tools/ui-scripts/shortcut-one-key-start.mitcad-ui): Keyboard
#      Shortcuts marks no conflict and OK saves the keys; in the 3D view
#      each two-key shortcut starts its command; in a drawing D starts
#      Dimension at once.
#   2. D for the 3D view's Dimension instead
#      (tools/ui-scripts/shortcut-one-key-start-pause.mitcad-ui): each
#      two-key shortcut starts its command alone, D and a pause start
#      Dimension, D and Esc nothing.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-shortcut-one-key-start-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-shortcut-one-key-start.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/shortcut-one-key-start.json" --save "$work/block.mitcad" || exit 1
mkdir -p "$XDG_CONFIG_HOME/Mitcad"
ui_start_display

run_script() { # the script's name, further lines of [shortcuts]
  # The keys as Keyboard Shortcuts saves them.
  printf '[shortcuts]\nsolid.fillet="D, F"\nsolid.chamfer="D, C"\nsolid.shell="D, S"\n%b' "$2" \
    > "$XDG_CONFIG_HOME/Mitcad/Mitcad.conf"
  export MITCAD_TEST_INPUT=$here/ui-scripts/$1.mitcad-ui
  ui_start_app --ui=qt --no-mcp --open "$work/block.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "the steps of $1 timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
}

run_script shortcut-one-key-start ''
ui_expect_log 'Keyboard Shortcuts saved' 'the reported keys are saved without a conflict'
ui_expect_log 'Command Fillet started' 'D, F starts Fillet in the 3D view'
ui_expect_log 'Drawing tool: Dimension' 'D starts Dimension in the drawing'
ui_expect_log 'TestDriver: done' 'every step of the reported keys passed'

# A key cleared in Keyboard Shortcuts is saved empty.
run_script shortcut-one-key-start-pause 'drawing.dimension=\nmake.dimension=D\n'
ui_expect_log 'Shortcut sequence: D, F' 'D, F starts Fillet alone'
ui_expect_log 'Shortcut sequence after the pause: D' 'D and a pause start Dimension'
ui_expect_log 'TestDriver: done' 'every step of D and the pause passed'
ui_finish 'UI one-key shortcut start'
