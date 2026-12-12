# SPDX-License-Identifier: MIT
# Shell of a block whose top edge loop is rounded with a variable radius
# (mitcad#4423, OCCT port patch 4423): a plate 1000 x 200 x 1 rounded 0.28
# at the edges' ends and 0.56 at their middle, hollowed 0.24 inside, and a
# block 4 x 3 x 2 rounded 0.21 / 0.42, hollowed 0.18, no face removed: one
# valid solid each, the cavity the inward offset of the body (its volume,
# the wall all round), points of the walls inside and the middle hollow.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_variable_rounding_loop.cpp)
add_test(NAME geometry.shell_variable_rounding_loop COMMAND test_geometry_loft_shell shell_variable_rounding_loop)
set_tests_properties(geometry.shell_variable_rounding_loop PROPERTIES TIMEOUT 300)
