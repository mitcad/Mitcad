# SPDX-License-Identifier: MIT
# Whether an edge is one point to OCCT, for the dressup's short edges that
# make a fillet try the tighter tolerances: a closed edge within its
# vertex's tolerance counts too (mitcad#5650).
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_one_point_edge.cpp)
add_test(NAME geometry.one_point_edge COMMAND test_geometry_fillet_o_s one_point_edge)
