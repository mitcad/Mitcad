# SPDX-License-Identifier: MIT
# A 4 x 3 x 2 mm block kept only where it meets a ball 4.92 mm across at its
# centre, shelled 0.18 mm inside with no face removed (mitcad#4426): the
# cavity of the block kept inside the ball shrunk by the wall, the wall's
# volume against the integrated construction, as built and turned.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_block_in_ball.cpp)
add_test(NAME geometry.shell_block_in_ball COMMAND test_geometry_loft_shell shell_block_in_ball)
set_tests_properties(geometry.shell_block_in_ball PROPERTIES TIMEOUT 300)
