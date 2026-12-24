# SPDX-License-Identifier: MIT
# A half-round notch through a drafted pocket's wall and its rounding,
# repeated by a Circular Pattern (MitCad Cloud report #2360, mitcad#6132), on
# the reporter's design found by its content id in cloud-2360/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (pattern-notch-hairline-wall-reported-test.py): with Adjust, Identical and
# Optimized, in preview and on OK, four notches with their roundings in one
# body; a Mirror, a Rectangular Pattern and a Pattern on Path put a second
# notch on the opposite wall, whose outline has an edge 0.002 mm long within
# its own vertex; one Extrude through both walls cuts both (skipped without
# the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.pattern_notch_hairline_wall_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/pattern-notch-hairline-wall-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/pattern-notch-hairline-wall-reported")
  set_tests_properties(cli.pattern_notch_hairline_wall_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "pattern notch hairline wall reported: skipped")
  if(WIN32)
    set_property(TEST cli.pattern_notch_hairline_wall_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
