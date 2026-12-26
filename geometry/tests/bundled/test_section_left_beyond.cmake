# SPDX-License-Identifier: MIT
# A clip whose boolean gives material back beyond the plane is taken as
# failed instead of shown as the body whole, and hollow bodies placed by a
# move are halved at x = 0 both ways (mitcad#6830).
target_sources(test_geometry_base PRIVATE tests/test_section_left_beyond.cpp)
target_link_libraries(test_geometry_base PRIVATE mitcad_geometry_analysis TKTopAlgo TKPrim TKBO)
add_test(NAME geometry.section_left_beyond COMMAND test_geometry_base section_left_beyond)
set_tests_properties(geometry.section_left_beyond PROPERTIES TIMEOUT 120)
