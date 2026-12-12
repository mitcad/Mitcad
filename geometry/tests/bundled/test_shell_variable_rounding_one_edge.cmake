# SPDX-License-Identifier: MIT
# Shell of a 10 mm cube whose one top edge is rounded with a variable radius
# 2 to 3, hollowed 1 inside with no face removed (mitcad#4459): one valid
# solid, the cavity the inward offset of the body (its volume, the wall all
# round, no edge as loose as the wall), points of the walls and under the
# rounding inside, the middle hollow.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_variable_rounding_one_edge.cpp)
add_test(NAME geometry.shell_variable_rounding_one_edge COMMAND test_geometry_loft_shell shell_variable_rounding_one_edge)
set_tests_properties(geometry.shell_variable_rounding_one_edge PROPERTIES TIMEOUT 300)
