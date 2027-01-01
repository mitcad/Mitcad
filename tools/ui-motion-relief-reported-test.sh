#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/MotionRelief.hpp app/view/NavigationTiming.hpp
# check-all sources: app/view/BodyStencil.cpp app/view/BodyStencil.hpp
# check-all sources: tools/ui-scripts/motion-relief-reported.mitcad-ui tools/ui-motion-relief-lib.sh
# check-all alone: the frame times of its three runs are compared with each other
# The reporter's assembly of MitCad Cloud report 2616 (mitcad#7385: about
# 850 parts, orbited at 10 frames per second), when the private test files
# have it (MITCAD_MITCAD_REPORTED, cloud-2616/, never committed; found by its
# content id, the test skipped without the folder and failed when the folder
# does not hold it). The same camera path (motion-relief-reported.mitcad-ui:
# an orbit, the wheel, an orbit, a pan, an orbit in Shaded) in three runs of
# one machine: every frame in full (MITCAD_VIEWPORT_MOTION=full), the same
# without anti-aliasing, and as the view decides by itself. In the last the
# second orbit is drawn in lighter frames, with fewer passes over the bodies
# and in less time each, and the picture at rest after the motions is the one
# a fresh drawing gives. Every navigation's timing and cost is printed.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-motion-relief-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
# shellcheck source=tools/ui-motion-relief-lib.sh
. "$here/ui-motion-relief-lib.sh"

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

mkdir -p "$root/build"
work=$(mktemp -d "${TMPDIR:-$root/build}/ui-motion-relief-reported.XXXXXX") || exit 2
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT
mkdir -p "$work/unpacked"
reported="${MITCAD_MITCAD_REPORTED:-/nonexistent}/cloud-2616"
for candidate in "$reported"/*.zip; do
  if [ -f "$candidate" ] && [ "$(content_id "$candidate")" = a721ffda ]; then
    (cd "$work/unpacked" && cmake -E tar xf "$candidate") || { ui_fail 'the reported archive was not unpacked'; exit 1; }
    break
  fi
done
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = e85340a5 ] && { design=$candidate; break; }
done < <(find "$work/unpacked" "$reported" -name '*.mitcad' 2> /dev/null | sort)
# The test files have the report's folder: a design not found there is a
# failure, not a skip, so the test cannot pass unseen when the filed archive
# is renamed or replaced.
if [ -z "$design" ] && [ -d "$reported" ]; then
  ui_fail "the test files' folder of the report holds neither the archive a721ffda nor the design e85340a5"
  exit 1
fi
if [ -z "$design" ]; then
  echo "skip the reported assembly of the private test files (MITCAD_MITCAD_REPORTED/cloud-2616)"
  echo "PASS: UI lighter frames in the reported assembly (skipped)"
  exit 0
fi
cp "$design" "$work/design.mitcad"
script=$here/ui-scripts/motion-relief-reported.mitcad-ui
ui_start_display
# The window comes once the design is open: 12 s and 26 s in its first check,
# on two machines (mitcad#8048). The wait ends as soon as it is there.
export UI_WINDOW_WAIT=180
# A window that stops answering says so in the log ("UI not responding"), with
# room for the slow steps of a software renderer: in its first check it stood
# still for over 600 s, and its log did not tell.
export MITCAD_HANG_WATCHDOG_MS=20000
# Without the origin's pick places, which nothing here reads: about a hundred
# picks each time the camera rests, 1 to 3 s of them in this assembly, that a
# user's window does not make (mitcad#5721).
export MITCAD_LOG_DATUM_PLACES=0

motion_run full full "$script" 600
full=$(motion_cost orbit 2)
export MITCAD_VIEWPORT_AA=off
motion_run without-anti-aliasing full "$script" 600
unset MITCAD_VIEWPORT_AA
motion_run by-itself auto "$script" 600
itself=$(motion_cost orbit 2)
# One pass of the faces and one of the edges for two of each, at least.
motion_compare "the reported assembly" "$full" "$itself" 1.9
ui_expect_log 'View drawn in full after its motion: ' "the view drawn in full after its motions"
ui_finish 'UI lighter frames in the reported assembly'
