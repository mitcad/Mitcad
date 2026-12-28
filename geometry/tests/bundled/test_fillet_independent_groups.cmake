# SPDX-License-Identifier: MIT
# What tells the groups of a fillet's edges apart that the geometry kernel
# rounds each on its own (a plate's three ribs, one 2 wide): no distance is
# measured between contours out of the roundings' reach of each other
# (mitcad#7266), and every rib's edges are rounded, the material exact.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_independent_groups.cpp)
target_link_libraries(test_geometry_fillet_f_n PRIVATE mitcad_geometry_analysis)
add_test(NAME geometry.fillet_independent_groups COMMAND test_geometry_fillet_f_n fillet_independent_groups)
set_tests_properties(geometry.fillet_independent_groups PROPERTIES TIMEOUT 300)
