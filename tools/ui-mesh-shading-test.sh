#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/OcctViewer.cpp app/view/MeshShading.cpp app/view/TexturedBody.hpp core/preview/src/shading.rs core/ffi/src/mesh_shading.rs
# Mesh bodies shaded with their sharp edges kept (mitcad#2795, GitHub
# mitcad/Mitcad#855). An STL file's nodes are shared by all the triangles
# around them; shaded with one averaged normal per node, a mesh's hard
# edges were rounded off and its flat faces showed false streaks. The view
# draws a mesh body from a copy of its triangles with each node copied
# once per smooth group (view/MeshShading.hpp).
#
# The control mesh: a half disc of radius 10 and height 5 (x from -10 to
# 10, y from 0 to 10), its arc in 16 pieces of 11.25°, its straight side a
# wall at right angles to the top, the bottom and the arc, its centres on
# the straight side, and one triangle without area (three nodes on the
# straight bottom edge), as meshes from files often have. 36 nodes, 69
# triangles. Drawn: each node on the arc once for its cap and once for the
# curved wall (the wall smooth), the arc's ends once more for the straight
# wall, the centres once for the cap and once for the straight wall: 76
# vertices, 68 triangles, the one without area left out. Measure picks the
# mesh's face (its hover drawn from the copy too).
#
# The same mesh with its face in a color of its own (Paint - Yellow) and
# with a texture (Plywood - Birch), made by mitcad-cli (mitcad#2852): each
# drawn from the same copy ("View mesh body <uid> shaded from its copy,
# face colors" / ", textured"), Measure still picking the colored face.
#
# Runs headless on Xvfb (see ui-test-lib.sh).
# Usage: tools/ui-mesh-shading-test.sh

source "$(dirname "$0")/ui-test-lib.sh"

CLI=${UI_CLI:-$(cd "$(dirname "$UI_APP")/.." && pwd)/tools/cli/mitcad-cli}
WORK=$(mktemp -d /tmp/mitcad-ui-mesh-shading.XXXXXX)
FILE=$WORK/control.mitcad
trap 'ui_cleanup; rm -rf "$WORK"' EXIT

# The half disc, counter-clockwise seen from outside.
awk 'BEGIN {
  n = 16; r = 10; h = 5; pi = atan2(0, -1)
  for (k = 0; k <= n; k++) { x[k] = r * cos(pi * k / n); y[k] = r * sin(pi * k / n) }
  # Nearly zero values printed as 0, so that the ends lie on y = 0.
  for (k = 0; k <= n; k++) {
    if (x[k] < 1e-9 && x[k] > -1e-9) x[k] = 0
    if (y[k] < 1e-9 && y[k] > -1e-9) y[k] = 0
  }
  print "solid control"
  for (k = 0; k < n; k++) {
    facet(0, 0, 0, x[k + 1], y[k + 1], 0, x[k], y[k], 0)
    facet(0, 0, h, x[k], y[k], h, x[k + 1], y[k + 1], h)
    facet(x[k], y[k], 0, x[k + 1], y[k + 1], 0, x[k + 1], y[k + 1], h)
    facet(x[k], y[k], 0, x[k + 1], y[k + 1], h, x[k], y[k], h)
  }
  facet(-r, 0, 0, 0, 0, 0, 0, 0, h); facet(-r, 0, 0, 0, 0, h, -r, 0, h)
  facet(0, 0, 0, r, 0, 0, r, 0, h);  facet(0, 0, 0, r, 0, h, 0, 0, h)
  # Without area: on the straight bottom edge.
  facet(-r, 0, 0, 0, 0, 0, r, 0, 0)
  print "endsolid control"
}
function facet(ax, ay, az, bx, by, bz, cx, cy, cz) {
  printf "facet normal 0 0 0\nouter loop\n"
  printf "vertex %.9g %.9g %.9g\nvertex %.9g %.9g %.9g\nvertex %.9g %.9g %.9g\n", ax, ay, az, bx, by, bz, cx, cy, cz
  printf "endloop\nendfacet\n"
}' > "$WORK/control.stl"
"$CLI" import "$WORK/control.stl" --save "$FILE" > "$WORK/cli.log" 2>&1 ||
  { cat "$WORK/cli.log"; ui_fail "mitcad-cli import"; }
grep -q "1 faces, 0 edges" "$WORK/cli.log" || { cat "$WORK/cli.log"; ui_fail "no mesh body imported"; }
# The mesh body's id and its face's name (JSON), for the looks below.
"$CLI" info "$FILE" --names > "$WORK/names.log" 2>&1 || { cat "$WORK/names.log"; ui_fail "mitcad-cli info"; }
read -r BODY FACE < <(python3 -c '
import json, re, sys
for line in open(sys.argv[1]):
    found = re.match(r"Faces of (\S+): (.*)$", line)
    if found:
        faces = json.loads(found.group(2))
        print(found.group(1), json.dumps(faces[0]["names"][0]))
        break
' "$WORK/names.log")
[ -n "$BODY" ] && [ -n "$FACE" ] || { cat "$WORK/names.log"; ui_fail "no face name of the mesh body"; }

ui_start_display
ui_start_app --open "$FILE"
ui_step "fit (F6)"                         ui_key F6
ui_expect_log "Bodies shown: " "the mesh shown"
ui_expect_log ": 36 nodes drawn as 76 vertices, 68 triangles, 1 without area left out" \
  "the mesh drawn with its sharp edges kept and its curved wall smooth"

# Its face is still the model's to pick.
ui_mark
ui_step "measure (search)"                 ui_command "Measure"
ui_expect_new "Pick face " "Measure offers the mesh body's face"
ui_step "cancel (Esc)"                     ui_key Escape
ui_expect_log "View mesh body $BODY shaded from its copy" "the plain mesh body drawn from its copy"
ui_stop_app

# The same mesh with its face in a color of its own, and with a texture
# (mitcad#2852): drawn from the same copy, the color and the texture on it.
cat > "$WORK/colored.json" << EOF
[{"cmd": "set_face_appearance", "uid": "$BODY", "faces": [$FACE], "appearance": "paint_yellow"}]
EOF
cat > "$WORK/textured.json" << EOF
[{"cmd": "set_body_appearance", "uid": "$BODY", "appearance": "plywood_birch"}]
EOF
for look in colored textured; do
  "$CLI" run "$WORK/$look.json" --open "$FILE" --save "$WORK/$look.mitcad" > "$WORK/$look.log" 2>&1 ||
    { cat "$WORK/$look.log"; ui_fail "mitcad-cli run ($look)"; }
done

ui_start_app --open "$WORK/colored.mitcad"
ui_expect_log "Opened $WORK/colored.mitcad" "the mesh with a face color opened"
ui_expect_log ": 36 nodes drawn as 76 vertices, 68 triangles, 1 without area left out" \
  "the colored mesh's copy made"
ui_expect_log "View mesh body $BODY shaded from its copy, face colors" \
  "the colored mesh drawn from its copy, its face's color on it"
ui_step "measure (search)"                 ui_command "Measure"
ui_expect_log "Pick face " "Measure offers the colored mesh body's face"
ui_step "cancel (Esc)"                     ui_key Escape
ui_stop_app

ui_start_app --open "$WORK/textured.mitcad"
ui_expect_log "Opened $WORK/textured.mitcad" "the textured mesh opened"
ui_expect_log ": 36 nodes drawn as 76 vertices, 68 triangles, 1 without area left out" \
  "the textured mesh's copy made"
ui_expect_log "View textured body $BODY: 1 textured looks" "the mesh drawn with its texture"
ui_expect_log "View mesh body $BODY shaded from its copy, textured" \
  "the textured mesh drawn from its copy"

ui_finish "UI mesh shading test"
