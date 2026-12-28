# SPDX-License-Identifier: MIT
# A planar face's Outer and Inner boundary lengths (mitcad#4132, GitHub
# mitcad/Mitcad#1367) on a 30 x 20 mm plate with holes of radius 4 and 2 mm
# (tests/measure_boundary_split.json): mitcad-cli measure prints its top
# face's outer 100 mm and inner 12 pi mm after the boundary length, 100 + 12
# pi mm.
add_test(NAME cli.measure_boundary_split_text
  COMMAND mitcad-cli measure "${CMAKE_CURRENT_SOURCE_DIR}/tests/measure_boundary_split.json" "F1.b0/F1:top")
set_tests_properties(cli.measure_boundary_split_text PROPERTIES PASS_REGULAR_EXPRESSION
  "boundary length 137\\.699112 mm, outer boundary length 100\\.000000 mm, inner boundary length 37\\.699112 mm")
if(WIN32)
  set_property(TEST cli.measure_boundary_split_text
    APPEND PROPERTY ENVIRONMENT_MODIFICATION "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
