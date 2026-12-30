# SPDX-License-Identifier: MIT
# The distance to one shape measured from many points, edges and faces with
# the shape loaded once (measured_distance.hpp) is the one a new measurement
# gives each time (mitcad#7190).
target_sources(test_geometry_loft_shell PRIVATE tests/test_measured_distance.cpp)
add_test(NAME geometry.measured_distance COMMAND test_geometry_loft_shell measured_distance)
set_tests_properties(geometry.measured_distance PROPERTIES TIMEOUT 60)
