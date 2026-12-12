# SPDX-License-Identifier: MIT
# A pad or boss standing on the removed face and reaching past its edge,
# shelled inside (mitcad#4425): the body is split along the removed face's
# plane, each part's wall built on its own and the walls joined within the
# body; one valid solid of the exact construction's volume (a turned pad on
# a cylinder's top and on a block's, a boss on a cone's top and hanging from
# a half torus's flat face, a turned pad hanging from it, mitcad#4477).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_part_past_the_edge.cpp)
add_test(NAME geometry.shell_part_past_the_edge COMMAND test_geometry_loft_shell shell_part_past_the_edge)
set_tests_properties(geometry.shell_part_past_the_edge PROPERTIES TIMEOUT 300)
