# SPDX-License-Identifier: MIT
# The same design gives the same STEP file (mitcad#3747): a component tree
# of three coloured parts written twelve times from new shapes has its
# colours' presentations in the order of their representation contexts,
# its occurrences numbered 1, 2, 3 in each file, and every file's DATA
# section is the first one's (OCCT added the presentations in the
# order of a map keyed by the shapes' place in memory, and numbered the
# occurrences by a counter running through the whole program).
target_sources(test_geometry_base PRIVATE tests/test_step_colour_order.cpp)
target_link_libraries(test_geometry_base PRIVATE mitcad_geometry_io)
add_test(NAME geometry.step_colour_order
  COMMAND test_geometry_base step_colour_order "${CMAKE_CURRENT_BINARY_DIR}/test-files/step_colour_order")
set_tests_properties(geometry.step_colour_order PROPERTIES TIMEOUT 120)
