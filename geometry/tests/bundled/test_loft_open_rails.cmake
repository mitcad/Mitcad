# SPDX-License-Identifier: MIT
# Rails along open sections of a surface loft (mitcad#3822, GitHub #1321):
# two lugs' facing edges with a rail from end to end on either side, the
# second section given either way round: one valid face with both rails on
# its boundary and no twist; a rail that misses a section is refused
# naming both; one rail at the end of open half circles.
target_sources(test_geometry_loft_shell PRIVATE tests/test_loft_open_rails.cpp)
add_test(NAME geometry.loft_open_rails COMMAND test_geometry_loft_shell loft_open_rails)
set_tests_properties(geometry.loft_open_rails PROPERTIES TIMEOUT 300)
