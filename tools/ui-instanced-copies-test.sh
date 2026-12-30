#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/InstancedCopies.cpp app/view/InstancedCopies.hpp
# check-all sources: app/view/ViewEdges.cpp app/view/ViewEdges.hpp app/view/MeshShading.cpp app/view/MeshShading.hpp
# check-all sources: app/framework/DisplayMeshes.cpp app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp
# check-all sources: app/framework/TestDriverViewPixels.cpp app/framework/TestDriverOrbitCenter.cpp tools/cli
# check-all sources: core/model/src/features/component_pattern.rs core/model/src/document/point_patterns.rs
# check-all sources: tools/ui-scripts/instanced-copies.mitcad-ui tools/ui-scripts/instanced-copies.json
# Instanced drawing of a component's copies (mitcad#3742): the input script
# tools/ui-scripts/instanced-copies.mitcad-ui on the design mitcad-cli makes
# from tools/ui-scripts/instanced-copies.json, a component pattern of 500
# copies of a cube, in the Floating and the Docked layout. The 500 copies
# are one object of the view (one instanced set); a click picks a copy in
# its own occurrence and its selection is drawn over the set; a copy hidden
# leaves the set, is not drawn and not picked; shown again it joins the set
# and is picked; Shaded with Hidden Edges makes the set again with its edges.
# (2000 copies until mitcad#5989: the per-body work of so many, the
# Browser's 16000 rows among it, made the two runs take over 200 s in a
# loaded check; a set is made from 8 copies on, so 500 prove the same.)
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-instanced-copies-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-instanced-copies.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
"$cli" run "$here/ui-scripts/instanced-copies.json" --save "$work/instanced-copies.mitcad" \
  > "$work/cli.log" 2>&1 || { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the design"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/instanced-copies.mitcad-ui
ui_start_display

# copies NAME [app arguments]: the script's steps in one layout.
copies() {
  local name=$1
  shift
  echo "=== Instanced copies, $name"
  local files=$work/$name
  mkdir -p "$files"
  export MITCAD_TEST_WORK=$files
  cp "$work/instanced-copies.mitcad" "$files/instanced-copies.mitcad"
  ui_start_app --ui=qt --no-mcp --no-recovery "$@" --open "$files/instanced-copies.mitcad"
  for _ in $(seq 1 1800); do
    kill -0 "$UI_RUNNER" 2> /dev/null || break
    sleep 0.2
  done
  kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail "$name: the instanced copies driver timed out"; exit 1; }
  wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
  UI_RUNNER=""
  ui_expect_log 'View body objects: 1 for 500 bodies (0 drawn alone, 500 copies in 1 instanced set)' \
    "$name: the 500 copies drawn as one object"
  ui_expect_log 'View body objects: 1 for 499 bodies (0 drawn alone, 499 copies in 1 instanced set)' \
    "$name: a hidden copy left the set"
  ui_expect_log 'View instanced set F1.b0: 500 copies, edges in their layers' \
    "$name: the set made again in Shaded with Hidden Edges"
  ui_expect_log 'TestDriver: done' "$name: picks, hiding and showing a copy"
}

# Not in the Docked twin, whose pass uses nothing this one leaves (mitcad#7777).
if ui_layout_pass floating; then
  copies "Floating" --chrome=floating
fi
if ui_layout_part docked; then
  copies "Docked" --chrome=docked
fi
ui_finish 'UI Instanced copies'
