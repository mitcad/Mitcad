# SPDX-License-Identifier: MIT
# Blocks with a notch, two pads or two bosses as wide as twice the wall,
# kept only where they meet a ball centred on the block, shelled inside with
# no face removed (mitcad#4445): the cavity of the block without its faces on
# the ball kept inside the ball shrunk by the wall, the wall's volume against
# the integrated construction, turned and moved far where the stress items
# are.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_block_in_ball_features.cpp)
add_test(NAME geometry.shell_block_in_ball_features COMMAND test_geometry_loft_shell shell_block_in_ball_features)
set_tests_properties(geometry.shell_block_in_ball_features PROPERTIES TIMEOUT 300)
