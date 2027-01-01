#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/resources/layout/default.json app/commands/SweepCommands.cpp
# check-all sources: app/commands/CreateCommands.cpp app/framework/Ribbon.cpp tools/ui-scripts/surface-curves.mitcad-ui
# The Surface tab's Curves group (mitcad#3532, GitHub mitcad/Mitcad#1166)
# through the real UI, the input script tools/ui-scripts/surface-curves.mitcad-ui,
# once in the Floating and once in the Docked layout, on a 20 mm cube that
# mitcad-cli makes: in a 1280 x 800 window the group's buttons (Curve on
# Face, Blend Curve, Intersection Curve, Offset Curve) and its menu of the
# curve commands; in a 900 x 700 window the group, or the tab's » that
# holds it, still in sight; the Solid tab's Create menu with Helix after Loft
# and its Curves submenu holding the same curve commands (mitcad#5358).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-surface-curves-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-surface-curves.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_INPUT=$here/ui-scripts/surface-curves.mitcad-ui
cat > "$work/cube.json" << 'JSON'
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
  {"cmd": "add_feature", "def": {"type": "extrude",
    "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"expect": {"bodies": 1}}
]
JSON
"$cli" run "$work/cube.json" --save "$work/cube.mitcad" > "$work/cli.log" 2>&1 || {
  cat "$work/cli.log"
  ui_fail "mitcad-cli"
}
ui_start_display

for layout in floating docked; do
  ui_layout_pass "$layout" || continue
  ui_start_app --ui=qt --no-mcp --chrome=$layout --open "$work/cube.mitcad"
  for _ in $(seq 1 600); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && ui_fail "the Curves group driver timed out ($layout)"
  wait "$UI_RUNNER" || ui_fail "the Curves group driver failed ($layout): $(grep -E 'TestDriver' "$UI_LOG" | tail -8)"
  UI_RUNNER=""
  ui_expect_log 'TestDriver: done' "the Surface tab's Curves group ($layout)"
  ui_expect_log 'Ribbon group SURFACE/CURVES buttons: surface.curve_on_face, solid.blend_curve, solid.intersection_curve, surface.offset_curve' \
    "the Curves group's buttons ($layout)"
  ui_expect_log 'Ribbon menu SURFACE/CURVES: ' "the Curves group's menu ($layout)"
  ui_expect_log 'Curve Through Points | Point Along Path | Curve on Face | Offset Curve | Silhouette Curve]' \
    "Solid > Create > Curves holds the same curve commands ($layout)"
  cp -f "$UI_LOG" "$work/$layout.log"
done
ui_finish 'UI Surface tab Curves group'
