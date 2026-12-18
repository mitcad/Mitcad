# SPDX-License-Identifier: MIT
# Extrude by distance, Join, on the reporter's design of MitCad Cloud report
# 2004 (mitcad#5207), the design under MITCAD_MITCAD_REPORTED in cloud-2004/:
# Upper shell, four profiles of a sketch whose projected edges miss its own
# curves by micrometres, is a straight 72 mm extrusion with vertical walls
# (the body gains the profiles' area times 72 mm, its box ends at z = 106),
# the body valid, every face meshed with its area and the outer wall's
# cylinder faces from z = 0 to 106; on a failure the faces, their meshes and
# the outer cylinder's vertical edges are printed
# (extrude-upper-shell-reported-test.py; skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.extrude_upper_shell_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/extrude-upper-shell-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --scripts "${CMAKE_CURRENT_SOURCE_DIR}/tests"
            --work "${CMAKE_CURRENT_BINARY_DIR}/extrude-upper-shell-reported")
  set_tests_properties(cli.extrude_upper_shell_reported PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "extrude upper shell reported: skipped")
  if(WIN32)
    set_property(TEST cli.extrude_upper_shell_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
