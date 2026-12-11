# SPDX-License-Identifier: MIT
# A cut of the wall between two pockets whose profile's side is turned by
# 1.3 micrometres off a pocket's wall (mitcad#4015): the plain cut and the
# cut within a tolerance give the one pocket (11 faces, no wall of no
# thickness kept), as with the sides exactly on the walls.
target_sources(test_geometry_booleans PRIVATE tests/test_cut_wall_between_pockets.cpp)
add_test(NAME geometry.cut_wall_between_pockets COMMAND test_geometry_booleans cut_wall_between_pockets)
