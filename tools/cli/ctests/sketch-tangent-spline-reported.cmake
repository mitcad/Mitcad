# SPDX-License-Identifier: MIT
# Tangent between an arc and a projected spline its end is held on, on the
# reporter's design of GitHub mitcad/Mitcad#2119 (mitcad#8057), found by the
# content id of the report's archive in github-2119/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (sketch-tangent-spline-reported-test.py): taken in either order with one
# degree of freedom less, the constraints and the links kept, and tangent at
# the held end after a save and an open, a drag, Undo and Redo and a full
# recompute (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.sketch_tangent_spline_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/sketch-tangent-spline-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/sketch-tangent-spline-reported")
  set_tests_properties(cli.sketch_tangent_spline_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "sketch tangent spline reported: skipped")
  if(WIN32)
    set_property(TEST cli.sketch_tangent_spline_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
