#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: core/model-base/src/abandon.rs core/ffi/src/kernel/abandon.rs
# check-all sources: core/model/src/document/plane_geometry/section.rs app/sketch
# check-all sources: app/framework/DocumentSession.cpp tools/cli
# check-all sources: tools/ui-scripts/sketch-section-gives-way.mitcad-ui
# check-all sources: tools/ui-scripts/sketch-section-snaps.json
# Lines committed in a sketch while its section read runs long
# (mitcad#4163, follow-up of mitcad#4098): the geometry kernel cannot stop
# inside one face's intersection with the plane, so a body's section goes
# on past the read's cancel on a thread of its own and the next read takes
# it. Through the real UI on a design that mitcad-cli makes
# (tools/ui-scripts/sketch-section-snaps.json: a cylinder and a sphere,
# Sketch1 on a plane through both), each body's section made 2 s longer,
# deaf to any cancel (MITCAD_TEST_CONTINUED_HANG), as one slow face of a
# large assembly: three lines committed one after the other
# (tools/ui-scripts/sketch-section-gives-way.mitcad-ui) each wait under a
# second for the read they cancel (from the log: "cancelled after" minus
# "gives way after"), each is added once, and the section snaps appear
# once the edits pause, the read completing with the sections the
# cancelled reads left running. Before, each commit waited for the body's
# whole section.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-sketch-section-gives-way-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
cli=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-sketch-section-gives-way.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_CONTINUED_HANG=2
export MITCAD_TEST_INPUT=$here/ui-scripts/sketch-section-gives-way.mitcad-ui
"$cli" run "$here/ui-scripts/sketch-section-snaps.json" --save "$work/section.mitcad" || exit 1
ui_start_display
ui_start_app --ui=qt --no-mcp --chrome=floating --open "$work/section.mitcad"
for _ in $(seq 1 600); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'sketch section gives way driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }

# Each read that gave way: how long the edit waited for it, from its
# "gives way after" to its "cancelled after" (both counted from the read's
# start). Prints one wait per line, in ms.
waits() {
  sed -n -E 's/.*Computing body geometry: gives way after ([0-9]+) ms$/g \1/p;
             s/.*Computing body geometry cancelled after ([0-9]+) ms$/c \1/p' "$UI_LOG" |
    awk '$1 == "g" { given = $2; next }
         $1 == "c" && given != "" { print $2 - given; given = "" }'
}
count=$(waits | wc -l)
[ "$count" -ge 1 ] || ui_fail 'no line commit gave a section read way'
longest=$(waits | sort -n | tail -1)
echo "info $count read(s) gave way; the longest wait ${longest:-none} ms"
if [ -n "$longest" ] && [ "$longest" -lt 1000 ]; then
  echo "ok   each commit waited under a second for the read it cancelled"
else
  ui_fail "a commit waited ${longest:-?} ms for the read it cancelled"
fi
added=$(grep -c 'Added line c[0-9]* from ' "$UI_LOG")
[ "$added" = 3 ] || ui_fail "$added lines added, not 3"
echo "ok   three lines, each added once"
grep -qE 'Sketch section geometry: [1-9][0-9]* curve' "$UI_LOG" ||
  ui_fail 'the section read did not complete after the edits'
echo "ok   the section completed after the edits"
ui_expect_log 'TestDriver: done' 'lines committed while the section read ran long'
ui_finish 'UI sketch section gives way'
