# SPDX-License-Identifier: MIT
# Two triangular prisms joined onto a block, their shared corner on the
# block's end face: one face per plane, and the inner triangle's floor
# edges and corner edge rounded and bevelled into valid closed solids
# (mitcad#4111, GitHub #1431).
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_touching_walls.cpp)
add_test(NAME geometry.fillet_touching_walls COMMAND test_geometry_fillet_t_z fillet_touching_walls)
set_tests_properties(geometry.fillet_touching_walls PROPERTIES TIMEOUT 300)
