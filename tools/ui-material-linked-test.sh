#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/browser/BrowserMaterialMenu.cpp app/browser/BrowserController.cpp app/print/MaterialTargets.cpp
# check-all sources: app/commands/MaterialCommands.cpp app/MainWindowContextMenu.cpp app/files/MainWindowEditInPlace.cpp
# check-all sources: core/model-api/src/material_targets.rs core/model/src/document/linked_looks.rs
# check-all sources: core/model/src/document/link_updates.rs core/model/src/document/component_options.rs
# check-all sources: core/model/src/document/edit_in_place.rs core/model-drawing tools/cli
# check-all sources: tools/ui-scripts/material-linked.mitcad-ui tools/ui-scripts/material-linked-holder.json
# check-all sources: tools/ui-scripts/material-linked-source.json tools/ui-scripts/material-linked-slider.json
# Materials of linked designs under the root's Assembly policy (mitcad#3485,
# follow-up of mitcad#3365) through the real UI
# (tools/ui-scripts/material-linked.mitcad-ui): Material ▸ in the Browser
# and in the 3D view shows what the linked design gives each body and a
# material set in the assembly instead; a pick offers Edit in Place and
# Open Linked Design and writes nothing here; the Material tool refuses
# such a component; Edit in Place of a design the user cannot write to is
# refused with why; Edit in Place, Material in the design, Save Source and
# Finish, and for a design linked with options Open Linked Design, Save and
# Update Link, bring the change in while the material set here stays; the
# ISO MATERIAL field of the holder's drawing of that linked component's
# occurrence follows (a linked component takes no drawing of its own in the
# holder: it changes only with its file). Then the wrapper exports
# that drawing from the saved holder with mitcad-cli and finds the new
# material in it.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-material-linked-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-material-linked.XXXXXX")
trap 'ui_cleanup; chmod -R u+w -- "${work:?}" 2>/dev/null; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/material-linked.mitcad-ui

# design json file: a design written by mitcad-cli, its output shown on a
# failure.
design() {
  "$cli" run "$1" --save "$2" > "$work/cli.log" 2>&1 ||
    { cat "$work/cli.log"; ui_fail "mitcad-cli could not make $(basename "$2")"; exit 1; }
}
design "$here/ui-scripts/material-linked-source.json" "$work/bracket.mitcad"
design "$here/ui-scripts/material-linked-source.json" "$work/locked.mitcad"
design "$here/ui-scripts/material-linked-slider.json" "$work/slider.mitcad"
# The holder made in the designs' folder: the links are the file names.
(cd "$work" && design "$here/ui-scripts/material-linked-holder.json" "$work/holder.mitcad") || exit 1
# A linked design the user cannot write to.
chmod a-w "$work/locked.mitcad" || exit 1
if [ -w "$work/locked.mitcad" ]; then
  ui_fail "locked.mitcad stays writable (run as a user that file modes bind)"
  exit 1
fi
cp "$work/locked.mitcad" "$work/locked-before.mitcad" || exit 1

ui_start_display
ui_start_app --ui=qt --no-mcp --no-recovery --open "$work/holder.mitcad"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2>/dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2>/dev/null && { ui_fail 'linked materials driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: quit' 'linked materials shown, sent to their design, brought in by Save Source and Update Link'

echo "--- The read-only design is as it was"
cmp -s "$work/locked.mitcad" "$work/locked-before.mitcad" || { ui_fail "locked.mitcad was written"; exit 1; }
echo "ok   locked.mitcad unchanged"

echo "--- The drawing exported from the saved holder"
(cd "$work" && "$cli" export-drawing "$work/holder.mitcad" "$work/slider-drawing.svg" --drawing D1) \
  > "$work/export.log" 2>&1 || { cat "$work/export.log"; ui_fail "mitcad-cli export-drawing failed"; exit 1; }
grep -q 'Test water' "$work/slider-drawing.svg" ||
  { ui_fail "the exported drawing does not name Test water"; exit 1; }
if grep -q 'Test nylon' "$work/slider-drawing.svg"; then
  ui_fail "the exported drawing still names Test nylon"
  exit 1
fi
echo "ok   the exported drawing's MATERIAL field names Test water"
ui_finish 'UI linked materials'
