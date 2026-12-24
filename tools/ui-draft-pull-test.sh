#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/commands/FaceCommands.cpp app/framework/CommandSession.cpp app/framework/Command.hpp
# check-all sources: core/model/src/features/draft.rs geometry/src/faceops.cpp core/import-replay/src/drafts.rs core/ipt/src/draft.rs
# check-all sources: tools/cli
# Draft's Pull Direction and Fixed Edges (mitcad#4619) through the real UI
# (mitcad#4767), on designs mitcad-cli makes:
#   1. Pull Direction apart from the Plane: a 60 x 40 x 20 block and a
#      cylinder standing along +Z beside it. The panel lists Plane, Faces,
#      Pull Direction and Fixed Edges in that order; the block's top face,
#      picked first, goes to Plane (it takes the picks while empty), the
#      front face to Faces, the cylinder's face to Pull Direction (its axis,
#      +Z). The front face turns 5 degrees about its top edge and widens
#      downwards: pulled along +Z instead of into the material from the top
#      face (-Z), 12000 tan 5 deg = 1049.864 mm3 more. Editing loads Plane
#      and Pull Direction.
#   2. Fixed Edges and no Plane: a half-tube (radii 17 and 20, 100 long
#      along Z, open towards +Y) with a slab in its bottom (the inner disk
#      below y = -10, 80 long); the slab's end face at z = 80 drafted 5
#      degrees about its straight top edge, pulled along +Y (the XZ origin
#      plane's normal): the body changes by the wedge between the face's
#      two positions, tan 5 deg times the integral over the depth t below
#      the edge of t times the disk's width there. Editing loads Pull
#      Direction and Fixed Edges with Plane empty.
#   3. A draft about a fixed edge whose plane is a plane fixed where it is
#      (as the .ipt import makes them), which the panel cannot show: the
#      edit opens with Plane empty and its fixed edge shown, keeps the plane,
#      and OK without changes leaves the body as it was.
#   4. An .ipt draft about fixed edges (the test files' part d0027e64 under
#      MITCAD_IPT_CORPUS, never committed; skipped without it): imported
#      through the window, the draft found in the timeline's search and
#      opened for editing shows its fixed edges, one per face, and OK
#      without changes rebuilds the same bodies.
# Parts 1 to 3 run here; 4, whose import takes most of the time, is
# UI_DRAFT_PULL_PART=ipt, which tools/ui-draft-pull-ipt-test.sh sets
# (mitcad#6062; run twice a day).
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-draft-pull-test.sh
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
root=$(cd "$here/.." && pwd)
. "$here/ui-test-lib.sh"
CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
mkdir -p "$root/build"
WORK=$(mktemp -d "$root/build/ui-draft-pull.XXXXXX")
trap 'ui_cleanup; rm -rf -- "${WORK:?}"' EXIT
UI_DRAFT_PULL_PART=${UI_DRAFT_PULL_PART:-main}
# No pixel is read here: the view draws without anti-aliasing and turns
# without animation.
export MITCAD_VIEWPORT_AA=off
mkdir -p "$UI_CONFIG/Mitcad"
printf '\n[view]\nanimate=false\n' >> "$UI_CONFIG/Mitcad/Mitcad.conf"
R='r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}'
TOP="F2:end($R)"
FRONT='F2:side(c1[c4,c2])'
TOP_FRONT="E{$TOP|$FRONT}"

if [ "$UI_DRAFT_PULL_PART" = main ]; then
# 1. A 60 x 40 x 20 block (Body1, F2.b0) and a cylinder along +Z beside it
# (F3.b0), 20 across and 20 high, about (100, 20).
cat > "$WORK/pull.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "cylinder",
    "plane": {"origin": [100, 20, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
    "center": [0, 0], "diameter": 20, "height": 20, "operation": "new_body"}}
]
EOF
# 2. The half-tube (F1.b0) and its slab (F4, joined into it by F6).
cat > "$WORK/tube.json" << 'EOF'
[
  {"cmd": "add_feature", "def": {"type": "cylinder",
    "plane": {"origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
    "center": [0, 0], "diameter": 40, "height": 100, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "cylinder",
    "plane": {"origin": [0, 0, -1], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
    "center": [0, 0], "diameter": 34, "height": 102, "operation": "cut", "participants": ["F1.b0"]}},
  {"cmd": "add_feature", "def": {"type": "box",
    "plane": {"origin": [0, 0, -1], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
    "corner": [-25, 0], "length": 50, "width": 25, "height": 102, "operation": "cut", "participants": ["F1.b0"]}},
  {"cmd": "add_feature", "def": {"type": "cylinder",
    "plane": {"origin": [0, 0, 0], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
    "center": [0, 0], "diameter": 34, "height": 80, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "box",
    "plane": {"origin": [0, 0, -1], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
    "corner": [-20, -10], "length": 40, "width": 30, "height": 82, "operation": "cut", "participants": ["F4.b0"]}},
  {"cmd": "add_feature", "def": {"type": "combine", "target": "F1.b0", "tools": ["F4.b0"], "operation": "join"}},
  {"expect": {"bodies": 1}}
]
EOF
# 3. The block's front face drafted about its top edge, the plane fixed
# where it is (no feature, no origin plane).
cat > "$WORK/kept.json" << EOF
[
  {"cmd": "sketch.create"},
  {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
  {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": "$R"}],
    "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
  {"cmd": "add_feature", "def": {"type": "draft", "body": "F2.b0", "faces": ["$FRONT"],
    "plane": {"origin": [0, 0, 20], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
    "fixed_edges": ["$TOP_FRONT"], "angle": 0.08726646259971647}},
  {"expect": {"feature": "Draft1", "status": "ok"}}
]
EOF
for design in pull tube kept; do
  "$CLI" run "$WORK/$design.json" --save "$WORK/$design.mitcad" > "$WORK/cli.log" 2>&1 ||
    { cat "$WORK/cli.log"; ui_fail "mitcad-cli ($design)"; }
done
fi # UI_DRAFT_PULL_PART main

# y_of "text": the y of the last "<text> at x,y" line.
y_of() { grep -F -- "$1 at " "$UI_LOG" | tail -1 | sed -n 's/.* at [0-9-]*,\([0-9-]*\).*/\1/p'; }

# volumes body: "was now" of the body's last volume change since the mark.
volumes() {
  tail -n +$((UI_MARK + 1)) "$UI_LOG" | sed -n "s/^Body .* ($1): volume \([0-9.]*\) -> \([0-9.]*\) mm3$/\1 \2/p" | tail -1
}

# unchanged: no body's volume changed since the mark, nothing failed.
unchanged() {
  if tail -n +$((UI_MARK + 1)) "$UI_LOG" | grep -E "^Body .*: volume [0-9.]+ -> [0-9.]+ mm3$|^Removed body |^New body "; then
    ui_fail "$1: the bodies changed"
  fi
  grep -q "Recompute failed" "$UI_LOG" && ui_fail "$1: a recompute failed"
  echo "ok   $1: the bodies as they were"
}

ui_start_display

if [ "$UI_DRAFT_PULL_PART" = main ]; then
echo "=== 1. Pull Direction apart from the Plane"
ui_start_app --open "$WORK/pull.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_mark
ui_step "draft (search)"                   ui_command "Draft"
ui_expect_new "Panel Draft input fixed_edges at" "the panel laid out"
plane_y=$(y_of "Panel Draft input plane")
faces_y=$(y_of "Panel Draft input faces")
pull_y=$(y_of "Panel Draft input pull")
edges_y=$(y_of "Panel Draft input fixed_edges")
[ -n "$plane_y" ] && [ -n "$faces_y" ] && [ -n "$pull_y" ] && [ -n "$edges_y" ] ||
  ui_fail "the inputs' places were not all logged"
[ "$plane_y" -lt "$faces_y" ] && [ "$faces_y" -lt "$pull_y" ] && [ "$pull_y" -lt "$edges_y" ] ||
  ui_fail "the panel's order is not Plane, Faces, Pull Direction, Fixed Edges (y $plane_y, $faces_y, $pull_y, $edges_y)"
echo "ok   Plane, Faces, Pull Direction, Fixed Edges in that order"
ui_mark
ui_step "pick the top face"                ui_click_pick "face F2.b0/$TOP"
ui_expect_new "Draft Plane: 1 face" "the first pick went to Plane"
ui_mark
ui_step "pick the front face"              ui_click_pick "face F2.b0/$FRONT"
ui_expect_new "Draft Faces: 1 face" "the next pick went to Faces"
ui_mark
ui_step "the Pull Direction input"         ui_click_logged "Panel Draft input pull"
ui_step "pick the cylinder's face"         ui_click_pick "face F3.b0/F3:side0"
ui_expect_new "Draft Pull Direction: 1 face" "the cylinder is the pull direction"
ui_step "angle 5"                          ui_type_in "Panel Draft input angle" "5"
ui_expect_new "Preview Draft: ok" "previewed"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added draft of 1 face(s), angle 5 deg" "draft added"
ui_expect_volume "Body Body1 (F2.b0): volume 48000.000 -> \([0-9.]*\) mm3" 49049.86396231109 \
  "pulled along +Z about the top face: the front widens downwards" 1e-6
ui_mark
ui_double_click_expect "Timeline Draft1" " with Draft" "editing Draft1"
ui_expect_new "Draft Plane: 1 face" "Plane loaded"
ui_expect_new "Draft Pull Direction: 1 face" "Pull Direction loaded"
ui_expect_new "Draft Fixed Edges: nothing" "no fixed edges"
ui_expect_new "Preview Draft: ok" "the edit previewed"
ui_step "cancel (Esc)"                     ui_key Escape
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "=== 2. Fixed Edges and a Pull Direction, no Plane"
ui_start_app --open "$WORK/tube.mitcad"
ui_step "top view (search)"                ui_command "Top View"
ui_step "fit (F6)"                         ui_key F6
ui_step "draft (search)"                   ui_command "Draft"
ui_mark
ui_step "the Faces input"                  ui_click_logged "Panel Draft input faces"
ui_step "pick the slab's end face"         ui_click_pick "face F1.b0/F4:top"
ui_expect_new "Draft Faces: 1 face" "the slab's end face picked"
ui_mark
ui_step "the Pull Direction input"         ui_click_logged "Panel Draft input pull"
ui_pick_origin_row XZ
ui_expect_new "Draft Pull Direction: 1 plane [plane xz]" "XZ's normal (+Y) the pull direction"
ui_mark
# (Pull Direction, which takes one pick, may have handed the picks on to
# Fixed Edges already; the click makes sure.)
ui_step "the Fixed Edges input"            ui_click_logged "Panel Draft input fixed_edges"
# The straight edge between the slab's end face and the face its cut left,
# among the pick places logged last.
edge=""
for _ in $(seq 1 25); do
  start=$(grep -n "Pick places:" "$UI_LOG" | tail -1 | cut -d: -f1)
  edge=$(tail -n +"${start:-1}" "$UI_LOG" | grep -F "Pick edge F1.b0/" | grep -F "F4:top" | grep -F "F5:side" |
    tail -1 | sed -n 's/^Pick edge \(F1\.b0\/.*\) at [0-9]*,[0-9]*$/\1/p')
  [ -n "$edge" ] && break
  sleep 0.2
done
[ -n "$edge" ] || ui_fail "no pick place for the straight edge between the slab's end and its cut"
ui_step "pick the straight edge"           ui_click_pick "edge $edge"
ui_expect_new "Draft Fixed Edges: 1 edge" "the straight edge the fixed edge"
grep -q "^Draft Plane: [1-9]" < <(tail -n +$((UI_MARK + 1)) "$UI_LOG") && ui_fail "a pick went to Plane"
ui_step "angle 5"                          ui_type_in "Panel Draft input angle" "5"
ui_expect_new "Preview Draft: ok" "previewed without a plane"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Added draft of 1 face(s), angle 5 deg" "draft added"
ui_expect_new " (F1.b0): volume " "the body changed"
read -r was now <<< "$(volumes F1.b0)"
[ -n "${now:-}" ] || ui_fail "no volume logged for the half-tube"
# The wedge between the face's two positions (Simpson's rule).
awk -v was="$was" -v now="$now" 'BEGIN {
  n = 20000; a = 0; b = 7; h = (b - a) / n; sum = 0
  for (i = 0; i <= n; i++) {
    t = a + i * h; y = -10 - t; sq = 289 - y * y; w = t * 2 * sqrt(sq > 0 ? sq : 0)
    sum += w * (i == 0 || i == n ? 1 : (i % 2 == 1 ? 4 : 2))
  }
  wedge = sin(5 * atan2(0, -1) / 180) / cos(5 * atan2(0, -1) / 180) * sum * h / 3
  d = now - was; if (d < 0) d = -d
  printf "     the wedge %.4f mm3, the change %.4f mm3\n", wedge, d
  exit !(d > 0 && (d - wedge) ^ 2 < (1e-3 * wedge) ^ 2)
}' || ui_fail "the half-tube changed by $was -> $now, not by the wedge about the edge"
echo "ok   the slab's end face turned about its straight edge"
ui_mark
ui_double_click_expect "Timeline Draft1" " with Draft" "editing Draft1"
ui_expect_new "Draft Plane: nothing" "Plane empty"
ui_expect_new "Draft Pull Direction: 1 plane [plane xz]" "Pull Direction loaded"
ui_expect_new "Draft Fixed Edges: 1 edge" "Fixed Edges loaded"
ui_expect_new "Preview Draft: ok" "the edit previewed"
ui_step "cancel (Esc)"                     ui_key Escape
grep -q "Recompute failed" "$UI_LOG" && ui_fail "a recompute failed"
ui_stop_app

echo "=== 3. A fixed plane the panel cannot show, kept"
ui_start_app --open "$WORK/kept.mitcad"
ui_step "fit (F6)"                         ui_key F6
ui_mark
ui_double_click_expect "Timeline Draft1" "Editing F3 with Draft" "editing Draft1"
ui_expect_new "Draft: keeps its plane, which gives the pull direction of its fixed edges" "the plane kept"
ui_expect_new "Draft Plane: nothing" "Plane empty"
ui_expect_new "Draft Fixed Edges: 1 edge" "its fixed edge shown"
ui_expect_new "Preview Draft: ok" "the edit previewed with the kept plane"
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited F3" "Draft1 edited"
ui_wait_idle
unchanged "OK without changes"
ui_stop_app

fi # UI_DRAFT_PULL_PART main

if [ "$UI_DRAFT_PULL_PART" = ipt ]; then
echo "=== 4. An .ipt draft about fixed edges"
# The test files' part d0027e64, found by its content id.
IPT=""
if [ -n "${MITCAD_IPT_CORPUS:-}" ]; then
  IFS=: read -ra dirs <<< "$MITCAD_IPT_CORPUS"
  for dir in "${dirs[@]}"; do
    [ -d "$dir" ] || continue
    while IFS= read -r -d '' file; do
      if [ "$(sha256sum "$file" | cut -c1-8)" = d0027e64 ]; then
        IPT=$file
        break 2
      fi
    done < <(find "$dir" -iname '*.ipt' -print0 2> /dev/null)
  done
fi
if [ -z "$IPT" ]; then
  echo "skip the .ipt draft: MITCAD_IPT_CORPUS has no part d0027e64"
  ui_finish "UI Draft pull direction and fixed edges"
  exit 0
fi
cp "$IPT" "$WORK/drafted.ipt" || ui_fail "cannot copy the part"
ui_start_app --open "$WORK/drafted.ipt" --no-native-dialogs
# The import of the whole part takes a few minutes.
for _ in $(seq 1 900); do
  grep -q "^Import report: drafted.ipt: " "$UI_LOG" && break
  ui_crashed && ui_fail "crashed during the import"
  sleep 1
done
grep -q "^Import report: drafted.ipt: " "$UI_LOG" || ui_fail "the part was not imported in 15 minutes"
echo "ok   $(grep "^Import report: drafted.ipt: " "$UI_LOG" | tail -1)"
ui_focus_dialog '^Import Report$'
ui_step "close the report (Enter)"         ui_key Return
ui_focus_main
ui_wait_idle
# Saved, so that the design says which draft has fixed edges.
ui_mark
ui_step "save as (Ctrl+Shift+S)"           ui_key ctrl+shift+s
ui_step "type the path, Enter"             ui_type_path "Save As" "$WORK/imported.mitcad"
ui_expect_new "Saved $WORK/imported.mitcad" "saved" 60
read -r uid count faces name < <(python3 -I -c '
import json, sys
found = []
def walk(value):
    if isinstance(value, dict):
        if value.get("type") == "draft" and value.get("fixed_edges") and "uid" in value:
            found.append(value)
        for item in value.values():
            walk(item)
    elif isinstance(value, list):
        for item in value:
            walk(item)
walk(json.load(open(sys.argv[1])))
if found:
    d = found[0]
    print(d["uid"], len(d["fixed_edges"]), len(d["faces"]), d.get("name", ""))
' "$WORK/imported.mitcad")
[ -n "${uid:-}" ] && [ -n "${name:-}" ] || ui_fail "the imported part has no draft about fixed edges"
[ "$count" = "$faces" ] || ui_fail "$name: $count fixed edges for $faces faces"
echo "ok   $name ($uid): $count fixed edges, one per face"
words() { if [ "$1" = 1 ]; then echo "1 $2"; else echo "$1 $3"; fi; }
ui_mark
ui_step "the timeline's search"            ui_click_logged "Timeline button search"
ui_expect_new "Timeline search opened" "the search field opened"
ui_mark
ui_step "type the draft's name"            xdotool type --delay 40 "$name"
ui_expect_new "Timeline search \"$name\": " "the draft found"
ui_mark
ui_step "go to it (Enter)"                 ui_key Return
ui_expect_new "Timeline search match 1 of " "the first match"
grep -F "Timeline search match 1 of " "$UI_LOG" | tail -1 | grep -qF ": $name (" ||
  ui_fail "the first match is not $name"
ui_expect_log "Timeline $name at " "$name in the timeline"
ui_mark
ui_double_click_expect "Timeline $name" "Editing $uid with Draft" "editing $name"
ui_expect_new "Draft Fixed Edges: $(words "$count" edge edges)" "its fixed edges shown" 120
ui_expect_new "Draft Faces: $(words "$faces" face faces)" "its faces shown" 120
ui_expect_new "Preview Draft: ok" "the edit previewed" 600
ui_mark
ui_step "OK (Enter)"                       ui_key Return
ui_expect_new "Edited $uid" "$name edited" 600
ui_wait_idle
unchanged "OK without changes"
ui_stop_app
fi # UI_DRAFT_PULL_PART ipt

ui_finish "UI Draft pull direction and fixed edges"
