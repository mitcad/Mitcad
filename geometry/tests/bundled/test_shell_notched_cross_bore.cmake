# SPDX-License-Identifier: MIT
# A cylinder 40 x 60 mm with a 4.8 mm notch on its top edge and an 8 mm
# cross bore 2 mm under its top, shelled 2.4 mm inside with no face removed
# (mitcad#4441): the bore's ends, nearer to the side than two walls, go with
# the bore when it is filled; the wall's volume against the cavity built
# from primitives, and points of the cavity and the wall.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_notched_cross_bore.cpp)
add_test(NAME geometry.shell_notched_cross_bore COMMAND test_geometry_loft_shell shell_notched_cross_bore)
set_tests_properties(geometry.shell_notched_cross_bore PROPERTIES TIMEOUT 300)
