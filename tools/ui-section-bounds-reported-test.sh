#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/InspectCommands.cpp app/framework/CommandSession.cpp app/MainWindowSection.cpp
# check-all sources: core/cpp/bridge/analysis.cpp geometry/analysis/src/trimmed_box.cpp geometry/analysis/src/common.cpp geometry/src/query.cpp
# check-all sources: core/model/src/document/analyses.rs
# Section Analysis' face picks on the reported design of GitHub
# mitcad/Mitcad#764 (mitcad#2668, after mitcad#2633), when the private test
# files have it (MITCAD_MITCAD_REPORTED, github-764/; never committed; its
# archive and design found by their content ids, the test skipped without
# them): one body (Body1, F16.b0 in Component1's placement O1), a bottle
# lofted from a rounded rectangle at Z 0 (its bottom face F16:start(...)),
# shelled 2 mm with its 27 mm neck open, an M27x3 thread modeled on the
# neck (its pieces F22:low_thread(F19:side(c194))#k and high_thread, the
# round ones about the Z axis); its appearance clear glass. Its box failed there, and Section Analysis could
# neither cut nor measure it ("could not cut Body1; it is shown whole").
#   1. Seen from below (Bottom View), Measure offers the loft's freeform
#      side, Section Analysis does not: a click on it leaves Faces/Plane
#      empty and shows no section.
#   2. The bottom face (planar) places the section on itself, its outward
#      normal straight down; Distance 48 mm into the body cuts the walls at
#      Z 48: an area and an outline, the body cut, no clip failure.
#   3. In the Isometric View a round piece of the neck's thread (the first
#      of those Section Analysis offers whose pick does) places the section
#      through the neck's axis (the Z axis), with the ring about that axis;
#      the bottle cut lengthwise, an area and an outline. (The neck's inner
#      wall is an offset surface, which Section Analysis does not offer.)
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-section-bounds-reported-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
mkdir -p "$root/build"
work=$(mktemp -d "$root/build/ui-section-bounds-reported.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${work:?}"' EXIT

# content_id file: the first 8 hex digits of its SHA-256.
content_id() {
  sha256sum "$1" | cut -c1-8
}

archive=""
for candidate in "${MITCAD_MITCAD_REPORTED:-/nonexistent}"/github-764/*.zip; do
  [ -f "$candidate" ] && [ "$(content_id "$candidate")" = 6758c73a ] && { archive=$candidate; break; }
done
if [ -z "$archive" ]; then
  echo "skip the reported design of the private test files (MITCAD_MITCAD_REPORTED/github-764)"
  echo "PASS: Section Analysis' face picks on the reported design (skipped)"
  exit 0
fi
mkdir -p "$work/reported"
(cd "$work/reported" && cmake -E tar xf "$archive") || ui_fail 'the reported archive was not unpacked'
design=""
while IFS= read -r candidate; do
  [ "$(content_id "$candidate")" = 36ce2a97 ] && { design=$candidate; break; }
done < <(find "$work/reported" -name '*.mitcad' | sort)
[ -n "$design" ] || ui_fail 'the reported archive holds no design 36ce2a97'

BODY=F16.b0
SIDE='F16:side(c12[c3,c4])#'
BOTTOM='F16:start('
THREAD='_thread(F19:side(c194))'

# last_plane: the last "Section analysis at" line since the mark, as
# "ox oy oz nx ny nz".
last_plane() {
  local line
  line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Section analysis at " | tail -1)
  [ -n "$line" ] || ui_fail "no section shown"
  python3 -c '
import json, sys
plane = json.loads(sys.argv[1].split("Section analysis at ", 1)[1])["plane"]
print(*plane["origin"], *plane["normal"])' "$line" || ui_fail "unreadable section line: $line"
}

# measured what: the area and outline of the last "Inspect Section
# Analysis: area A, length L" since the mark, both more than zero.
measured() {
  local line area length
  ui_expect_new "Inspect Section Analysis: area " "$1: measured" 30
  line=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Inspect Section Analysis: area " | tail -1)
  read -r area length <<< "$(sed -n 's/.*: area \([-0-9.e+]*\), length \([-0-9.e+]*\).*/\1 \2/p' <<< "$line")"
  python3 -c 'import sys; sys.exit(0 if float(sys.argv[1]) > 0 and float(sys.argv[2]) > 0 else 1)' \
    "${area:-0}" "${length:-0}" || ui_fail "$1: no area or outline: $line"
  echo "ok   $1: area $area, length $length"
}

# no_clip_failure what: since the mark, the body was not shown whole for a
# failed clip and the panel measured without an error.
no_clip_failure() {
  local since
  since=$(tail -n +$((UI_MARK + 1)) "$UI_LOG")
  echo "$since" | grep -F "Section: $BODY shown whole" && ui_fail "$1: the body was shown whole"
  echo "$since" | grep -F "Section clip warning: " && ui_fail "$1: a clip warning"
  echo "$since" | grep -F "Inspect Section Analysis: failed" && ui_fail "$1: the measure failed"
  echo "ok   $1: cut, no clip failure"
}

ui_start_display
ui_start_app --open "$design"
ui_expect_log "Bodies shown: $BODY" "the bottle shown"

echo "--- 1. The freeform side is no plane"
ui_step "bottom view (search)"             ui_command "Bottom View"
ui_step "fit (F6)"                         ui_key F6
ui_wait_idle
ui_mark
ui_step "measure (search)"                 ui_command "Measure"
ui_expect_new "Pick face $BODY/$BOTTOM" "Measure offers the bottom face"
ui_expect_new "Pick face $BODY/$SIDE" "Measure offers the loft's freeform side"
side_at=$(ui_pick_at "face $BODY/$SIDE")
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Measure cancelled" "Measure cancelled"
ui_mark
ui_step "section analysis (search)"        ui_command "Section Analysis"
ui_expect_new "Command Section Analysis started" "Section Analysis started"
ui_expect_new "Pick face $BODY/$BOTTOM" "the bottom face can be picked"
ui_wait_idle
ui_sync
start=$(grep -n "Pick places:" "$UI_LOG" | tail -1 | cut -d: -f1)
tail -n +"${start:-1}" "$UI_LOG" | grep -F "Pick face $BODY/$SIDE" &&
  ui_fail "Section Analysis offers the freeform side as a plane"
echo "ok   the freeform side is not offered"
ui_mark
ui_step "click the freeform side" \
  xdotool mousemove $side_at click 1
ui_wait_idle
ui_sync
since=$(tail -n +$((UI_MARK + 1)) "$UI_LOG")
echo "$since" | grep -F "Section Analysis Faces/Plane: 1 " && ui_fail "a click on the freeform side was taken as the plane"
echo "$since" | grep -F "Section analysis at " && ui_fail "a click on the freeform side showed a section"
echo "ok   still asks for a face, edge or plane"

echo "--- 2. The bottom face"
ui_mark
ui_step "pick the bottom face"             ui_click_pick "face $BODY/$BOTTOM"
ui_expect_new "Section Analysis Faces/Plane: 1 face [face $BOTTOM" "the bottom face is the plane"
ui_expect_new "Section analysis at " "the section shown at once"
read -r ox oy oz nx ny nz <<< "$(last_plane)"
python3 -c 'import sys; o, n = float(sys.argv[1]), float(sys.argv[2]); sys.exit(0 if abs(o) < 1e-6 and abs(abs(n) - 1) < 1e-9 else 1)' \
  "$oz" "$nz" || ui_fail "the section is not on the bottom face: origin $ox $oy $oz, normal $nx $ny $nz"
echo "ok   on the bottom face, normal $nx $ny $nz"
# Distance along the face's normal, into the body: 48 mm up.
into=$(python3 -c 'import sys; print("-48" if float(sys.argv[1]) < 0 else "48")' "$nz")
ui_mark
ui_step "Distance $into mm"                ui_type_in "Panel Section Analysis input offset" "$into"
ui_expect_new "Section analysis at " "the section moved"
read -r ox oy oz nx ny nz <<< "$(last_plane)"
python3 -c 'import sys; sys.exit(0 if abs(float(sys.argv[1]) - 48) < 1e-6 else 1)' "$oz" ||
  ui_fail "the section is not at Z 48: origin $ox $oy $oz, normal $nx $ny $nz"
measured "the walls at Z 48"
ui_wait_idle
no_clip_failure "the walls at Z 48"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Section Analysis cancelled" "cancelled"

echo "--- 3. A round face of the neck's thread"
ui_step "isometric view (search)"          ui_command "Isometric View"
ui_step "fit (F6)"                         ui_key F6
ui_wait_idle
ui_mark
ui_step "section analysis (search)"        ui_command "Section Analysis"
ui_expect_new "Command Section Analysis started" "Section Analysis started"
ui_expect_new "Pick face $BODY/F22:" "the thread's faces can be picked"
ui_wait_idle
ui_sync
# The thread's pieces Section Analysis offers (round ones: it offers no
# freeform face), where the places were logged last; the first whose pick
# places the section through the neck's axis.
start=$(grep -n "Pick places:" "$UI_LOG" | tail -1 | cut -d: -f1)
mapfile -t places < <(tail -n +"${start:-1}" "$UI_LOG" | grep -F "Pick face $BODY/" | grep -F "$THREAD" |
  sed -n 's/.*Pick face [^/]*\/\(.*\) at \([0-9]*\),\([0-9]*\)$/\2 \3 \1/p')
[ "${#places[@]}" -gt 0 ] || ui_fail "Section Analysis offers no face of the neck's thread"
echo "ok   Section Analysis offers ${#places[@]} faces of the neck's thread"
found=""
for place in "${places[@]:0:6}"; do
  read -r px py name <<< "$place"
  ui_mark
  ui_step "pick $name" xdotool mousemove $((X + px * UI_SCALE)) $((Y + py * UI_SCALE)) click 1
  ui_wait_idle
  ui_sync
  picked=$(tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -F "Section Analysis Faces/Plane: 1 face [face " | tail -1)
  [[ $picked == *"$THREAD"* ]] || { echo "note: the click at $name took: ${picked:-nothing}"; continue; }
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -qF "Section analysis at " || continue
  read -r ox oy oz nx ny nz <<< "$(last_plane)"
  if python3 -c '
import sys
ox, oy, oz, nx, ny, nz = map(float, sys.argv[1:7])
sys.exit(0 if abs(nz) < 1e-9 and abs(ox * nx + oy * ny) < 1e-6 else 1)' "$ox" "$oy" "$oz" "$nx" "$ny" "$nz"; then
    found=$picked
    break
  fi
  echo "note: $picked placed the section at origin $ox $oy $oz, normal $nx $ny $nz"
done
[ -n "$found" ] || ui_fail "no face of the neck's thread placed the section through the neck's axis"
echo "ok   ${found#*Faces/Plane: } placed it through the neck's axis, normal $nx $ny $nz"
ui_expect_new "Manipulator Section Analysis angle at" "a ring about the face's own axis"
measured "the bottle cut lengthwise"
ui_wait_idle
no_clip_failure "the bottle cut lengthwise"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_new "Command Section Analysis cancelled" "cancelled"

grep -F "could not cut" "$UI_LOG" && ui_fail "Section Analysis could not cut the body"
ui_finish "UI Section Analysis' face picks on the reported design"
