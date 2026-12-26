# SPDX-License-Identifier: MIT
# A flange's rounded corners seen square in a drawing view are quarter arcs,
# not whole circles, on the reporter's design of GitHub #1948 (mitcad#6790),
# found by its content id in github-1948/ under MITCAD_MITCAD_REPORTED, with
# the real kernel (drawing-corner-arcs-reported-test.py): Corner Round's
# 10 mm and Fillet's 5 mm in the view projected to the right, no whole circle
# in any of the sheet's three views, as reported, with hidden lines and from
# the triangulation (skipped without the design; the kernel's own cases are in
# geometry/tests/test_drawing.cpp, "rounded corners seen square").
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.drawing_corner_arcs_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/drawing-corner-arcs-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/drawing/corner-arcs-reported")
  set_tests_properties(cli.drawing_corner_arcs_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "drawing corner arcs reported: skipped")
  if(WIN32)
    set_property(TEST cli.drawing_corner_arcs_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
