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
#      Dimension at once. G, L given to the 3D view's Dimension does
#      nothing in the drawing, which stays open, while G, N (the drawing's
#      Line) and G, F (Fit) work there, and starts it in the 3D view after
#      the drawing is closed (mitcad#7189).
#   2. D given to the 3D view's Dimension too (mitcad#6800,
#      tools/ui-scripts/shortcut-one-key-start-pause.mitcad-ui): OK saves
#      it beside the drawing's D; in the 3D view D, F starts
#      Fillet alone, D and a pause start Dimension, D and Esc
#      nothing; in the drawing D starts the drawing's Dimension.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-shortcut-one-key-start-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-shortcut-one-key-start.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
# A 10 ms tick and a 60 ms settle after an input, in place of 50 and 250 ms
# (mitcad#7357, as tools/ui-cube-navigate-test.sh): the scripts wait for what
# each step logs. Where nothing may happen they sleep 1.5 s, longer than the
# 1 s pause of a shortcut that waits for its next key, whatever the pace.
export MITCAD_TEST_STEP_MS=10 MITCAD_TEST_SETTLE_MS=60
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

run_script shortcut-one-key-start 'make.dimension="G, L"\nview.fit="G, F"\ndrawing.line="G, N"\n'
ui_expect_log 'Keyboard Shortcuts saved' 'the reported keys are saved without a conflict'
ui_expect_log 'Command Fillet started' 'D, F starts Fillet in the 3D view'
ui_expect_log 'Drawing tool: Dimension' 'D starts Dimension in the drawing'
ui_expect_log 'Command Dimension started' "G, L starts the 3D view's Dimension in the 3D view"
ui_expect_log 'Drawing tool: Line' 'G, N starts Line in the drawing, which G, L left open'
ui_expect_log 'TestDriver: done' 'every step of the reported keys passed'

run_script shortcut-one-key-start-pause 'make.dimension=Ctrl+Alt+F9\n'
ui_expect_log 'Keyboard Shortcuts key: Dimension | 3D View = D' "D given to the 3D view's Dimension"
ui_expect_log 'Keyboard Shortcuts saved' "it is saved beside the drawing's D"
ui_expect_log 'Shortcut sequence: D, F' 'D, F starts Fillet alone'
ui_expect_log 'Shortcut sequence after the pause: D' 'D and a pause start Dimension'
ui_expect_log 'Drawing tool: Dimension' "D starts the drawing's Dimension in the drawing"
ui_expect_log 'TestDriver: done' 'every step of D and the pause passed'
ui_finish 'UI one-key shortcut start'
