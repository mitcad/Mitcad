# SPDX-License-Identifier: MIT
# Sweep of a circle along a Composite Curve of a line, a Blend Curve and a
# line in no plane on the reported design of MitCad Cloud report #2302
# (mitcad#5958), in cloud-2302/ under MITCAD_MITCAD_REPORTED
# (sweep-exact-sides-reported-test.py): the body is one valid solid, the
# sides along the two lines are cylinders of the circle's radius and only the
# Blend Curve's is a B-spline, and the body holds the circle's area times the
# path's length (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sweep_exact_sides_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sweep-exact-sides-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sweep-exact-sides-reported")
  set_tests_properties(cli.sweep_exact_sides_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sweep exact sides reported: skipped")
  if(WIN32)
    set_property(TEST cli.sweep_exact_sides_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
