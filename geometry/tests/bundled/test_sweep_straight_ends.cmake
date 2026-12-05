# SPDX-License-Identifier: MIT
# Sweeps and pipes along paths in no plane that run straight at a point
# (mitcad#3489, GitHub #1178): a Blend Curve of degree 5 between skew lines
# (its ends straight, its Frenet frame not defined there) swept with a
# square at End Scale 1 is a valid solid of the square's area times the
# path's length, its end cap the whole square; at 0.99 it tapers. Also with
# a hole, from the middle of the path, along a spline that starts straight
# and as Pipe; a blend of degree 3 and one in a plane build as before.
target_sources(test_geometry_loft_shell PRIVATE tests/test_sweep_straight_ends.cpp)
add_test(NAME geometry.sweep_straight_ends COMMAND test_geometry_loft_shell sweep_straight_ends)
set_tests_properties(geometry.sweep_straight_ends PROPERTIES TIMEOUT 300)
