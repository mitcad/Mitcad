#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/PickContext.cpp app/PickContext.hpp app/OcctViewer.cpp app/framework/CommandSessionPreviewPicks.cpp
# check-all sources: app/commands/FilletCommands.cpp tools/cli geometry/src/item_origin.cpp
# check-all sources: tools/ui-scripts/pick-short-edges-reported.mitcad-ui tools/ui-scripts/pick-short-edges-reported.json
# Two thickness edges of a sheet picked one after another into one
# Chamfer and one Fillet set (mitcad#5463), on the reported design of
# cloud report #2085 when the private test files have it
# (MITCAD_MITCAD_REPORTED, cloud-2085/; never committed; its archive and
# design found by their content ids, the test skipped without them), its
# Home view set through mitcad-cli to look into the slot the design cut
# last (tools/ui-scripts/pick-short-edges-reported.json). Both bottom
# corners' thickness edges join Edges, and OK chamfers and rounds them
# (tools/ui-scripts/pick-short-edges-reported.mitcad-ui), in the Floating
# layout at device pixel ratio 1.5, as reported.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-pick-short-edges-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/cloud-2085/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = c14c9b5d ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/cloud-2085)"
  echo "PASS: UI thickness edges of a sheet picked into one set (skipped)"
  exit 0
fi

# The reporter's device pixel ratio, on a screen 1.5 times as large in
# device pixels (1600 x 1000 logical pixels).
export QT_SCALE_FACTOR=1.5 UI_SCREEN_WIDTH=2400 UI_SCREEN_HEIGHT=1500
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-pick-short-edges-reported.XXXXXX") || exit 1
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/reported"
(cd "$work/reported" && cmake -E tar xf "$archive") || ui_fail 'the reported archive was not unpacked'
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 25a82d12 ] && { design=$candidate; break; }
done < <(find "$work/reported" -name '*.mitcad' | sort)
[ -n "$design" ] || ui_fail 'the reported archive holds no design 25a82d12'
"$cli" run "$here/ui-scripts/pick-short-edges-reported.json" --open "$design" \
  --save "$work/pick-short-edges-reported.mitcad" > "$work/setup.log" 2>&1 ||
  { cat "$work/setup.log" >&2; exit 1; }

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/pick-short-edges-reported.mitcad-ui
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/pick-short-edges-reported.mitcad"
for _ in $(seq 1 1800); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'the reported thickness edges driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
ui_expect_log 'TestDriver: done' 'both slot corners picked into one set, chamfered and rounded'
ui_finish 'UI thickness edges of a reported sheet picked into one Chamfer and one Fillet set'
