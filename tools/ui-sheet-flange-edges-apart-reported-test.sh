#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/SheetCommands.cpp core/model/src/sheet/pick.rs core/model/src/sheet/folded/flange_edges.rs
# check-all sources: core/model/src/document/flat_patterns.rs tools/ui-scripts/sheet-flange-edges-apart-reported.mitcad-ui
# One Flange on four edges that do not meet, picked in the view, on the
# reported design of MitCad Cloud report #1531 (mitcad#4051), when the
# private test files have it (MITCAD_MITCAD_REPORTED, cloud-1531/; never
# committed; its archive and design found by their content ids, the test
# skipped without them): the ends of the two side flaps of a flat sheet of
# five panels, each picked as the edge between its wall and the sheet's
# joined front or back (the picks the report's Flange refused with "Select a
# straight edge of a flat face of the sheet."). In an edit of SheetFlange1 the
# round end of a slot is refused with its own reason, and the three
# other ends picked beside its own give no failure; a new Flange on the four
# edges, after the four single flanges are deleted, builds and holds the
# volume they held (the input script
# tools/ui-scripts/sheet-flange-edges-apart-reported.mitcad-ui says how).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sheet-flange-edges-apart-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

folder="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-1531"
design_source=""
archive=""
for candidate in "$folder"/*.mitcad; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 22ee50d2 ] && { design_source=$candidate; break; }
done
if [ -z "$design_source" ]; then
  for candidate in "$folder"/*.zip; do
    [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 5d6d7e3e ] && { archive=$candidate; break; }
  done
fi
if [ -z "$design_source" ] && [ -z "$archive" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-1531)"
  echo "PASS: UI one Flange on the reported four edges that do not meet (skipped)"
  exit 0
fi

mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sheet-flange-edges-apart-reported.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/reported"
if [ -n "$archive" ]; then
  (cd "$work/reported" && cmake -E tar xf "$archive") || ui_fail 'the reported archive was not unpacked'
  while IFS= read -r candidate; do
    [ "$(content_id "$candidate")" = 22ee50d2 ] && { design_source=$candidate; break; }
  done < <(find "$work/reported" -name '*.mitcad' | sort)
  [ -n "$design_source" ] || ui_fail 'the reported archive holds no design 22ee50d2'
fi
# A copy in the work folder, so that nothing is written beside the
# reported files.
design=$work/reported.mitcad
cp "$design_source" "$design" || ui_fail 'the reported design was not copied'

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/sheet-flange-edges-apart-reported.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sheet flange edges apart reported driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
# What the picks and previews did, for a reader of the output.
grep -E '^(Flange Edge|Preview Flange|Panel Flange error)' "$UI_LOG" | sed 's/^/note: /' | head -30
ui_expect_log 'Editing F29 with Flange' 'SheetFlange1 opens for editing'
ui_expect_log 'Panel Flange error: Edge 2: The edge is curved; a flange goes on straight edges' \
  'a curved edge is refused with its own reason'
ui_expect_log 'Flange Edge: 4 edges ' 'four edges picked into one Flange'
ui_expect_log 'Added Flange as F' 'one Flange on the four edges was added'
ui_expect_log 'TestDriver: done' 'one Flange on four edges that do not meet, new and in an edit, gives no failure'
ui_finish 'UI one Flange on the reported four edges that do not meet'
