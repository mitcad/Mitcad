# SPDX-License-Identifier: MIT
# A chamfer and, as the control, a fillet on one piece of a rim that a seam
# cuts in two (a radial hole across a rod's seam), repeated with the hole by
# Rectangular Pattern, Pattern on Path (turned along a circle, and straight),
# Pattern at Points, Table Pattern (by turns and by places) and Mirror (with
# and without edges_by_name), with the real kernel (mitcad#4808, the
# follow-up of mitcad#4715; pattern-rim-pieces-test.py): copies whose rims
# are whole are rounded like the original, copies on the seam match by name
# as before, each with the original's area and no sharp rim edge left; a
# copy off the rod keeps the warning, and Pattern at Points still refuses a
# target whose copy has no rim.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.pattern_rim_pieces
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/pattern-rim-pieces-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/pattern-rim-pieces")
  set_tests_properties(cli.pattern_rim_pieces PROPERTIES TIMEOUT 900
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
  if(WIN32)
    set_property(TEST cli.pattern_rim_pieces APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
