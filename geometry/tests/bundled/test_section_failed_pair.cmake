# SPDX-License-Identifier: MIT
# A section and a clip whose plane the kernel could not intersect with a
# face it crosses are refused in words instead of giving a wrong section; a
# failed pair of faces that only touch changes nothing (mitcad#6115).
target_sources(test_geometry_base PRIVATE tests/test_section_failed_pair.cpp)
target_link_libraries(test_geometry_base PRIVATE mitcad_geometry_analysis TKG2d TKG3d TKTopAlgo TKPrim TKBO)
add_test(NAME geometry.section_failed_pair COMMAND test_geometry_base section_failed_pair)
set_tests_properties(geometry.section_failed_pair PROPERTIES TIMEOUT 120)
