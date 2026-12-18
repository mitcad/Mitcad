# SPDX-License-Identifier: MIT
# Round edges seen at an angle on the quick path, on the reporter's drawing
# (mitcad#4961, cloud report #1939; MITCAD_MITCAD_REPORTED,
# drawing-round-edges-angle-reported-test.py): an imported caster's sheet
# written as SVG with the stroke trace. Some views come from the
# triangulation. In each isometric view the round edges are B-splines and no
# curve ends near another curve's end without meeting it (the rings' "cut and
# shifted" pieces). The sheet is also written as DXF. Skipped without the
# design.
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
