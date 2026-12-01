# SPDX-License-Identifier: MIT
# Roundings at a pocket's corners whose ends take a narrow floor face away,
# ended on the faces beyond grown up to them (OCCT port patch 2713), on a
# case of MITCAD_GEOMETRY_CASES written by the import's dressup dump
# (mitcad#2713): one corner within the import's tolerance of the file's
# faces (mitcad#2877) and the eight at once, the file's result.
target_sources(test_geometry_fillet_a_e PRIVATE tests/test_fillet_corners_in_time_case.cpp)
target_link_libraries(test_geometry_fillet_a_e PRIVATE mitcad_geometry_analysis)
add_test(NAME geometry.fillet_corners_in_time_case COMMAND test_geometry_fillet_a_e fillet_corners_in_time_case)
set_tests_properties(geometry.fillet_corners_in_time_case PROPERTIES TIMEOUT 300)
