#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/files/MainWindowEditInPlace.cpp app/files/MainWindowLinks.cpp app/files/LinkLines.cpp
# check-all sources: core/model/src/document/edit_in_place.rs core/model/src/document/link_updates.rs core/model/src/document/link_references.rs core/model/src/document/linked_results.rs core/model/src/document/unbuilt_bodies.rs core/model-api/src/edit_in_place.rs tools/cli
# check-all sources: tools/ui-scripts/edit-in-place-sheet.mitcad-ui tools/ui-scripts/edit-in-place-sheet-part.json tools/ui-scripts/edit-in-place-sheet-holder.json
# Edit in Place of a linked sheet metal design (mitcad#6946): a sketch on a
# planar face of its bent Contour Flange, given geometry and a constraint,
# moved to the XY origin plane, opened again and finished; Save and Finish
# Edit in Place leave the flange's body in the assembly's Browser and view,
# also a second time (tools/ui-scripts/edit-in-place-sheet.mitcad-ui).
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
trap ui_cleanup EXIT
# In the test's own data folder, which goes with it.
work=$UI_DATA/designs
mkdir -p "$work"
export MITCAD_TEST_WORK=$work
export MITCAD_TEST_INPUT=$here/ui-scripts/edit-in-place-sheet.mitcad-ui
"$cli" run "$here/ui-scripts/edit-in-place-sheet-part.json" --save "$work/bracket.mitcad" || exit 1
# The holder made in the bracket's folder: the link is bracket.mitcad.
(cd "$work" && "$cli" run "$here/ui-scripts/edit-in-place-sheet-holder.json" --save "$work/holder.mitcad") || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/holder.mitcad"
for _ in $(seq 1 450); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail 'edit in place sheet driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: quit' 'The Contour Flange stays in the assembly after two edits in place'
ui_finish 'UI Edit in Place of a sheet metal design'
