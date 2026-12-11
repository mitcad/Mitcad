# SPDX-License-Identifier: MIT
# A planar face's Outer and Inner boundary lengths (mitcad#4132, GitHub
# mitcad/Mitcad#1367) on a 30 x 20 mm plate with holes of radius 4 and
# 2 mm (tests/measure_boundary_split.json): the measure query gives its top
# and bottom faces outer 100 mm and inner 12 pi mm beside the total
# 100 + 12 pi mm, a side face its total alone; mitcad-cli measure prints the
# two after the boundary length, and nothing of them for the side face.
add_test(NAME cli.measure_boundary_split
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/measure_boundary_split.json")
add_test(NAME cli.measure_boundary_split_text
  COMMAND mitcad-cli measure "${CMAKE_CURRENT_SOURCE_DIR}/tests/measure_boundary_split.json" "F1.b0/F1:top")
set_tests_properties(cli.measure_boundary_split_text PROPERTIES PASS_REGULAR_EXPRESSION
  "boundary length 137\\.699112 mm, outer boundary length 100\\.000000 mm, inner boundary length 37\\.699112 mm")
add_test(NAME cli.measure_boundary_split_side_text
  COMMAND mitcad-cli measure "${CMAKE_CURRENT_SOURCE_DIR}/tests/measure_boundary_split.json" "F1.b0/F1:side0")
set_tests_properties(cli.measure_boundary_split_side_text PROPERTIES
  PASS_REGULAR_EXPRESSION "boundary length 80\\.000000 mm"
  FAIL_REGULAR_EXPRESSION "outer boundary length")
if(WIN32)
  set_property(TEST cli.measure_boundary_split cli.measure_boundary_split_text cli.measure_boundary_split_side_text
    APPEND PROPERTY ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
