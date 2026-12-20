# SPDX-License-Identifier: MIT
# Round edges seen at an angle on the quick path, on the reporter's drawing
# (mitcad#4961, cloud report #1939; MITCAD_MITCAD_REPORTED,
# drawing-round-edges-angle-reported-test.py): an imported caster's sheet
# written as SVG with the stroke trace. Some views come from the
# triangulation. In each isometric view the round edges are B-splines and no
# curve ends near another curve's end without meeting it (the rings' "cut and
# shifted" pieces), and each seen edge's curve ends where it meets another
# line's end or lies on a seen line it goes behind (no piece lost; the hub's
# rings behind the fork's plates); the outlines that end in the open are
# listed, and in views 6 and 7 they end where the exact path's do
# (mitcad#5633: the views projected again with MITCAD_DRAWING_TRACE=exact),
# or where the quick path finds a face of another shape in front of the
# outline by the exact geometry (its `covered(…,other-shape=1)` trace note:
# there the outline goes into another, overlapping component). The segments
# the quick path's repair of such outlines drew seen (its `open-moved=`
# notes) lie on the exact path's seen lines in every view that has any
# (mitcad#5771: those views projected with the exact algorithm too).
# The sheet is also written as DXF. Skipped without the design.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.drawing_round_edges_angle_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-round-edges-angle-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/drawing/round-edges-angle-reported")
  set_tests_properties(cli.drawing_round_edges_angle_reported PROPERTIES TIMEOUT 3600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "drawing round edges at an angle reported: skipped")
endif()
