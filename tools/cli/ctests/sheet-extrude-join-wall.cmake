# SPDX-License-Identifier: MIT
# An Extrude Join in a flange wall's plane, drawn up to a 30-degree contour
# flange's outside surface, keeps the body sheet metal (mitcad#5114, cloud
# report #1965) with the real kernel: a Flange on the rest of the edge
# beside it and the Flat Pattern of the whole part build; a tapered Join
# keeps the taper's words and a Join across the contour flange's bend says
# that it runs into it at an angle, naming Corner Seam
# (tests/sheet_extrude_join_wall.json). The reported design itself
# (sheet-extrude-join-wall-reported-test.py, in cloud-1965/ under
# MITCAD_MITCAD_REPORTED): Extrude1 keeps Body1 sheet metal without a
# remark, the report's Flange on the free part of the edge builds and the
# Flat Pattern is valid (skipped without the design).
add_test(NAME cli.sheet_extrude_join_wall
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/sheet_extrude_join_wall.json")
set_tests_properties(cli.sheet_extrude_join_wall PROPERTIES TIMEOUT 300)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sheet_extrude_join_wall_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sheet-extrude-join-wall-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sheet-extrude-join-wall-reported")
  set_tests_properties(cli.sheet_extrude_join_wall_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sheet extrude join wall reported: skipped")
endif()
