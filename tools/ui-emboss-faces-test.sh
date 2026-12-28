#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/EmbossCommands.cpp app/framework/TestDriver.cpp tools/cli
# check-all sources: core/model/src/features/emboss.rs geometry/src/emboss.cpp geometry/src/emboss_projection.cpp
# check-all sources: tools/ui-scripts/emboss-faces.mitcad-ui tools/ui-scripts/emboss-faces.json
# check-all sources: geometry/src/revolve.cpp geometry/src/face_join.cpp geometry/src/split.cpp
# Emboss onto several faces of one body, New Body and New Component
# (mitcad#4694, the panel's side of mitcad#4633) through the real UI, once
# in the Floating and once in the Docked layout, on a design that
# mitcad-cli makes (tools/ui-scripts/emboss-faces.json: a rod whose side is
# two faces split at z = 20 by Split Face, mitcad#4935, and a rectangle
# across that edge): both faces
# picked in Face with Method Projection, OK raises the rectangle across
# them into the rod; edited from the timeline, both faces come back picked
# and New Body makes the raised shape its own body; a second Emboss made
# with New Body, then edited to New Component, puts its body in a component
# of its own; the rod is unchanged by both. The steps are
# tools/ui-scripts/emboss-faces.mitcad-ui, which
# tools/ui-windows-emboss-faces-test.ps1 and tools/ui-macos-emboss-faces-test.sh
# run on Windows and macOS.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-emboss-faces-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-emboss-faces.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/emboss-faces.mitcad-ui
"$cli" run "$here/ui-scripts/emboss-faces.json" --save "$work/faces.mitcad" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail "mitcad-cli"
}
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  # A copy each: the run leaves the design changed and unsaved.
  cp -f "$work/faces.mitcad" "$work/faces-$layout.mitcad"
  ui_start_app --ui=qt --no-mcp --chrome=$layout --open "$work/faces-$layout.mitcad"
  for _ in $(seq 1 900); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the emboss faces driver timed out ($layout)"
  wait "$UI_RUNNER" || ui_fail "the emboss faces driver failed ($layout): $(grep -E 'TestDriver' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'Added emboss (Raise) of 1 profile(s) on 2 faces, projected, depth 1' \
    "raised across both faces ($layout)"
  ui_expect_log 'Added emboss (New Body) of 1 profile(s) on 2 faces, projected, depth 1' \
    "New Body across both faces ($layout)"
  ui_expect_log 'Emboss: Raise or Sink = New Component' "New Component chosen in the edit ($layout)"
  ui_expect_log 'TestDriver: done' "both faces back in the edits, the rod unchanged by New Body and New Component ($layout)"
  cp -f "$UI_LOG" "$work/$layout.log"
done
ui_finish 'UI emboss several faces'
