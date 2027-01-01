# SPDX-License-Identifier: MIT
# Delete Face of a wall of a closed channel through a body: the channel
# filled, its walls deleted together (mitcad#4226); a synthetic blind tunnel
# in a block. The reported deletes are the same test with `--reported`, run by
# cli.delete_channel_wall_reported on the design's own stored bodies.
target_sources(test_geometry_loft_shell PRIVATE tests/test_delete_channel_wall.cpp)
add_test(NAME geometry.delete_channel_wall COMMAND test_geometry_loft_shell delete_channel_wall)
set_tests_properties(geometry.delete_channel_wall PROPERTIES TIMEOUT 300)
