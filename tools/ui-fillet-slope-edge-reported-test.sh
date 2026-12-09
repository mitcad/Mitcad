#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/framework/CommandSession.cpp app/framework/CommandSessionPreviewPicks.cpp
# check-all sources: app/framework/CommandSessionHold.cpp app/OcctViewer.cpp app/commands/FilletCommands.cpp
# check-all sources: geometry/src/item_origin.cpp tools/ui-scripts/fillet-slope-edge-reported.mitcad-ui
# check-all sources: app/MainWindow.cpp app/framework/TestDriverPicks.cpp
# A pick on Fillet's preview in an edit of the reported design of GitHub
# mitcad/Mitcad#1334 (mitcad#3827), when the private test files have it
# (MITCAD_MITCAD_REPORTED, github-1334/; never committed; its archive and
# design found by their content ids, the test skipped without them): the
# last feature, Fillet3, edited from the timeline; Set 2 › Edges takes the
# slope's far edge clicked on the preview and, with Ctrl held, on the
# part's own body, as the same one edge; clicked while the preview is
# still computed (the reported case: the view takes no pick while a job
# runs, and the click was lost), it is kept and taken once the preview has
# ended; OK keeps both sets (the input script
# tools/ui-scripts/fillet-slope-edge-reported.mitcad-ui says how).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-fillet-slope-edge-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/github-1334/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = f4b52543 ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/github-1334)"
  echo "PASS: UI a pick on Fillet's preview takes the reported slope's far edge (skipped)"
  exit 0
fi

mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-fillet-slope-edge-reported.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/reported"
(cd "$work/reported" && cmake -E tar xf "$archive") || ui_fail 'the reported archive was not unpacked'
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = c0a20f44 ] && { design=$candidate; break; }
done < <(find "$work/reported" -name '*.mitcad' | sort)
[ -n "$design" ] || ui_fail 'the reported archive holds no design c0a20f44'

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/fillet-slope-edge-reported.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'Fillet slope edge driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
# What the previews and the picks did, for a reader of the output.
grep -E '^(Preview Fillet|Computing preview|Fillet Edges|Fillet .* not taken: |Click while the model comput)' "$UI_LOG" | sed 's/^/note: /' | head -30
ui_expect_log 'Editing F20 with Fillet' 'Fillet3 opens for editing with its preview'
ui_expect_log 'Fillet Edges: 2 edges' "the slope's far edge joins Set 2"
ui_expect_log 'Preview hidden (Ctrl held)' 'Ctrl held hides the preview'
ui_expect_log 'Click while the model computed: taken, edge' 'a click while the preview computes is taken once it has ended'
ui_expect_log 'Edited F20' 'OK keeps both sets'
ui_expect_log 'TestDriver: done' "the slope's far edge is taken once, with the preview shown and hidden"
ui_finish "UI a pick on Fillet's preview takes the reported slope's far edge"
