#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/OcctViewer.hpp app/view/ViewTessellation.hpp
# check-all sources: app/framework/DisplayMeshes.cpp app/MainWindow.cpp app/commands/SurfaceCommands.cpp
# check-all sources: tools/ui-scripts/highlight-unmeshed-faces-reported.mitcad-ui
# The reported case of GitHub mitcad/Mitcad#1592 (mitcad#4652, the case of
# mitcad#4562) on the reporter's design when the private test files have
# it (MITCAD_MITCAD_REPORTED, github-1592/; never committed; its archive
# and design found by their content ids, the test skipped without them):
# the timeline's hover of Shell1 after an edit of BoundarySurface2 ran
# OCCT's mesher on the UI thread over faces the edit's display meshing had
# left without a mesh, and the window stopped answering while its memory
# ran out. The input script
# tools/ui-scripts/highlight-unmeshed-faces-reported.mitcad-ui does the
# reporter's steps (the edit and its OK, an orbit, the edit again with its
# continuity rows removed and Cancel, the timeline's hover and selection of
# Shell1, the body hovered in the view). Expected:
#   - the timeline's hover highlights Shell1's 15 faces;
#   - no line of the hang watchdog (on at 15 s), the driver done;
#   - the app's memory stays under kMaxRssKb all along.
# Noted for the reader (MITCAD_MESH_TRACE=1 on): whether the edit's display
# meshing left faces without a mesh, and how many faces a highlight left
# unfilled.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-highlight-unmeshed-faces-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"

# The most memory the app may hold (VmRSS, kB): the reported run went to
# about 32 GB; the design itself needs a small part of this.
kMaxRssKb=6291456

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/github-1592/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = b5611d06 ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/github-1592)"
  echo "PASS: UI highlights of the reported design's unmeshed faces (skipped)"
  exit 0
fi

mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-highlight-unmeshed-faces-reported.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/reported"
(cd "$work/reported" && cmake -E tar xf "$archive") || ui_fail 'the reported archive was not unpacked'
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = f07ecd5c ] && { design=$candidate; break; }
done < <(find "$work/reported" -name '*.mitcad' | sort)
[ -n "$design" ] || ui_fail 'the reported archive holds no design f07ecd5c'

export MITCAD_TEST_WORK=$work MITCAD_TEST_STEP_MS=100
export MITCAD_TEST_INPUT=$here/ui-scripts/highlight-unmeshed-faces-reported.mitcad-ui
export MITCAD_MESH_TRACE=1 MITCAD_HANG_WATCHDOG_MS=15000
ui_start_display
ui_start_app --ui=qt --no-mcp --open "$design"
peak=0
for _ in $(seq 1 3000); do
  kill -0 "$UI_RUNNER" 2> /dev/null || break
  rss=$(awk '/^VmRSS:/ {print $2}' "/proc/$(ui_app_pid)/status" 2> /dev/null)
  [ -n "${rss:-}" ] && [ "$rss" -gt "$peak" ] && peak=$rss
  if [ "$peak" -gt "$kMaxRssKb" ]; then
    ui_fail "the app's memory grew to ${peak} kB"
    exit 1
  fi
  sleep 0.2
done
kill -0 "$UI_RUNNER" 2> /dev/null && { ui_fail 'reported unmeshed faces driver timed out'; exit 1; }
wait "$UI_RUNNER" || { cat "$UI_LOG" >&2; exit 1; }
echo "note: the app's memory at most ${peak} kB"
# What the run's display meshing and highlights did, for a reader.
grep -E '^Display meshes of [^:]*: .*could not be meshed|^View highlight faces without a mesh left unfilled: ' "$UI_LOG" |
  sort | uniq -c | sed 's/^/note: /' | head -20
ui_expect_log 'Edited F24' 'BoundarySurface2 edited and kept'
ui_expect_log 'Command Boundary Surface cancelled' 'the second edit cancelled'
ui_expect_log 'Timeline hover highlighted: F30 15' "the timeline's hover highlights Shell1's 15 faces"
if grep -F '[hang watchdog]' "$UI_LOG"; then
  ui_fail "the window stopped answering"
fi
echo "ok   no line of the hang watchdog"
ui_expect_log 'TestDriver: done' "Shell1 hovered and selected, the window answering"
ui_finish "UI highlights of the reported design's unmeshed faces"
