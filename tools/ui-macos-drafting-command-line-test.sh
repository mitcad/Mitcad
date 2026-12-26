#!/usr/bin/env bash
# SPDX-License-Identifier: MIT
# check-all sources: app/drawings app/framework/TestDriver.cpp app/framework/TestDriverModel.cpp tools/cli
# check-all sources: core/model-api/src/drafting_line.rs core/drafting/src/command core/model/src/drawing core/model-leaves/src/drawing
# check-all sources: tools/ui-scripts/drafting-command-line.mitcad-ui tools/ui-scripts/drafting-command-line.json
# The 2D drafting command line under a drawing's sheet (mitcad#4735): the
# shared input script tools/ui-scripts/drafting-command-line.mitcad-ui of
# tools/ui-drafting-command-line-test.sh in the Qt frontend, with the same
# alias file (`ln, line`): the alias, points, U, Enter, Enter again, Esc
# and Line's option Close typed.
set -uo pipefail
here=$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)
. "$here/ui-macos-lib.sh"
if [ "$#" != 3 ]; then
  echo 'usage: ui-macos-drafting-command-line-test.sh <app> <cli> <output>' >&2
  exit 2
fi
ui_init "$1" "$3"
cli=$2
UI_TIMEOUT=180
export MITCAD_TEST_WORK=$UI_OUT/files
mkdir -p "$MITCAD_TEST_WORK"
"$cli" run "$here/ui-scripts/drafting-command-line.json" --save "$MITCAD_TEST_WORK/drafting.mitcad" || exit 1
# The user's alias file: a comment and one alias of the user's own.
printf "; the test's aliases\nln, line\n" > "$MITCAD_TEST_WORK/drafting-aliases.txt"
export MITCAD_DRAFTING_ALIASES=$MITCAD_TEST_WORK/drafting-aliases.txt
MITCAD_TEST_INPUT=$here/ui-scripts/drafting-command-line.mitcad-ui \
  ui_run_app drafting-command-line --ui=qt --no-recovery --no-mcp --open "$MITCAD_TEST_WORK/drafting.mitcad"
ui_expect_log '^Drafting commands: Line, L, LN, Zoom, Z, Pan, P, Grip Edit, Polyline, PL, Circle, C, Arc, A, Rectangle, REC, Polygon, POL, Ellipse, EL, Spline, SPL, Point, PO, Construction Line, XL, Ray, Donut, DO, Revision Cloud, Wipeout, Erase, E, Move, M, Copy, CO, Rotate, RO, Scale, SC, Mirror, MI, Stretch, S, Align, AL, Array, AR, Draw Order, DR, Offset, O, Trim, TR, Extend, EX, Fillet, F, Chamfer, CHA, Break, BR, Break at Point, Join, J, Block, B, Insert, I, Insert Array, Attribute Definition, ATT, Edit Attributes, ATE, Explode, X, Lengthen, LEN, Text, DT, Multiline Text, T, Leader, LE, Multileader, MLD, Table, TB, Text Style, ST, Edit Text, ED, Hatch, H, Gradient, GD, Edit Block, BE, Close Block, BC, Measure, MEA, Distance, DI, Area, AA, List, LI, LS, CopyClip, CopyBase, PasteClip, Annotation Scale, Object Scale, Add Current Scale, Remove Current Scale, Reset Annotation Positions, Scale List, UCS, UCS Icon, UCSICON, Linear, DLI, Aligned, DAL, Angular, DAN, Radius, DRA, Diameter, DDI, Ordinate, DOR, Baseline, DBA, Continue, DCO, Arc Length, DAR, Dimension Style, D, DST, Dimension Override, DOV, Geometric Constraint, GCON, Dimensional Constraint, DCON, Delete Constraints, DELCON, Constraint Bar, CBAR, Dynamic Constraint Display, DCDISPLAY, Attach External Reference, XA, External References, XR, Visibility State, Plot, PRINT, Purge, PU, Audit, Overkill, Dynamic Value, Line Type, LT, Match Properties, MA, Units, UN, Variable, SET, U, Undo, Redo, Quick Select, Select Similar, Select, Layer, LA, Thaw All Layers, Turn All Layers On, Layer Off, Layer Freeze, Layer Lock, Layer Unlock, Layer Delete, Layer Merge, Change to Current Layer, Boundary, BO, Region, REG, Union, UNI, Subtract, SU, Intersect, IN, Attach Image, IAT, Image Clip, ICL, Image Adjust, Image Frame, Transparency, Attach PDF, PDF Clip, PDF Adjust, Underlay Layers, PDF Object Snap, Edit Spline, SPE, Edit Polyline, PE, Write Block, W, Convert Plot Styles, Recover, Clip External Reference, XC, Clip Frame, Open Reference, Edit Reference, Close Reference, View, V, Sketch Dimension, Add Symbol, SY' "the alias file gave completion the user's alias"
ui_expect_log '"undo":"Line in the paper space of Sheet1 of Drawing1"' 'Enter ended Line as one undo step'
ui_expect_log '"ended":"cancelled"' 'Esc ended the command started again'
ui_expect_log '^TestDriver: model text entity[.]end = \[100,20\]$' 'Close drew the segment back to the first point'
ui_expect_log '^TestDriver: done' 'the command line took the typed command, points, U, Enter, Esc and Close'
ui_expect_no_log 'TestDriver: FAIL' 'no failed command line assertion'
[ "$UI_FAILURES" = 0 ] || exit 1
echo 'PASS: Qt drafting command line'
