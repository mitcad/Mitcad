# SPDX-License-Identifier: MIT
# A solid put together from given faces (mitcad#6787): two cones that meet in
# a sharp crease between two planes, valid, of the exact volume and named;
# an open one, an edge off its face and one off its vertex refused.
target_sources(test_geometry_sheet PRIVATE tests/test_exact_body.cpp)
add_test(NAME geometry.exact_body COMMAND test_geometry_sheet exact_body)
