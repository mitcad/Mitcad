#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/MainWindowAnnotations.cpp app/view/MeshShading.cpp app/OcctViewer.cpp app/framework/TestDriver.cpp
# check-all sources: core/preview/src/mesh_outline.rs core/ffi/src/mesh_shading.rs core/model-api/src/annotations.rs
# check-all sources: core/cpp/bridge/analysis.cpp geometry/analysis/src/measure.cpp tools/cli
# check-all sources: tools/ui-scripts/annotation-mesh-outline.mitcad-ui tools/ui-scripts/annotation-mesh-outline.json
# An annotation on a mesh body selected in the view through the real UI
# (mitcad#6849, GitHub mitcad/Mitcad#1806): the steps of
# tools/ui-scripts/annotation-mesh-outline.mitcad-ui on the design that
# mitcad-cli makes (annotation-mesh-outline.json, run in the work folder,
# where it writes its STL files). The mesh's sharp edges are outlined in the
# view's pixels, no face filled, and gone with a click on an empty place; a
# smooth closed mesh is outlined too; the outline and the arrow go with a
# changed mesh. In the default layout: the outline is the view's own, and
# tools/ui-annotation-selection-test.sh has the selection in both. The
# design stays in build/ui-annotation-mesh-outline, overwritten by the next
# run.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-annotation-mesh-outline-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
work=$root/build/ui-annotation-mesh-outline
mkdir -p "$work"
# Without the design locks of a run stopped while its design was open (mitcad#6030).
ui_clear_design_locks "$work"
trap 'ui_cleanup' EXIT
file=$work/annotation-mesh-outline.mitcad
(cd "$work" && "$cli" run "$here/ui-scripts/annotation-mesh-outline.json" --save "$file") > "$work/cli.log" 2>&1 ||
  { cat "$work/cli.log"; echo "FAIL: mitcad-cli: the mesh bodies and their notes"; exit 1; }
export MITCAD_TEST_INPUT=$here/ui-scripts/annotation-mesh-outline.mitcad-ui
export MITCAD_TEST_WORK=$work
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$file"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
UI_RUNNER=""
ui_expect_log 'TestDriver: done' 'a mesh outlined while its note is selected, and only then'
ui_finish 'UI annotation mesh outline'
