# SPDX-License-Identifier: MIT
# A failed intersection of a section's plane with a face that ends short of
# it, although the face's surface goes on past it, does not refuse the
# section (mitcad#6330).
target_sources(test_geometry_base PRIVATE tests/test_section_failed_pair_trimmed.cpp)
target_link_libraries(test_geometry_base PRIVATE mitcad_geometry_analysis TKG2d TKG3d TKTopAlgo TKBO)
add_test(NAME geometry.section_failed_pair_trimmed COMMAND test_geometry_base section_failed_pair_trimmed)
set_tests_properties(geometry.section_failed_pair_trimmed PROPERTIES TIMEOUT 120)
