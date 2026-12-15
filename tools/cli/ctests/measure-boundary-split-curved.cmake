# SPDX-License-Identifier: MIT
# A curved face's Outer and Inner boundary lengths (mitcad#4688, GitHub
# mitcad/Mitcad#1544) on a quarter of a tube (outer radius 50, 40 high) with
# two round holes of radius 6 through its wall, beside a drilled plate
# (tests/measure_boundary_split_curved.json): the measure query gives the
# outer wall, a trimmed cylindrical face, outer 50 pi + 80 mm and its holes'
# rims as inner beside the total, alone and as Selection 2 beside the
# plate's planar top face; mitcad-cli measure prints the two after the
# boundary length.
add_test(NAME cli.measure_boundary_split_curved
  COMMAND mitcad-cli run "${CMAKE_CURRENT_SOURCE_DIR}/tests/measure_boundary_split_curved.json")
add_test(NAME cli.measure_boundary_split_curved_text
  COMMAND mitcad-cli measure "${CMAKE_CURRENT_SOURCE_DIR}/tests/measure_boundary_split_curved.json" "F1.b0/F1:side0")
set_tests_properties(cli.measure_boundary_split_curved_text PROPERTIES PASS_REGULAR_EXPRESSION
  "boundary length 316\\.1046[0-9]* mm, outer boundary length 237\\.0796[0-9]* mm, inner boundary length 79\\.0250[0-9]* mm")
if(WIN32)
  set_property(TEST cli.measure_boundary_split_curved cli.measure_boundary_split_curved_text
    APPEND PROPERTY ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
