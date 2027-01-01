# SPDX-License-Identifier: MIT
# Cuts that leave a wall 2e-5 mm thick or a ring 1e-3 mm thick (mitcad#8038):
# the wall and the ring stay, with their faces, area and volume, at 1/100, 1
# and 1000 times their size.
target_sources(test_geometry_booleans PRIVATE tests/test_cut_leaves_thin_walls.cpp)
add_test(NAME geometry.cut_leaves_thin_walls COMMAND test_geometry_booleans cut_leaves_thin_walls)
