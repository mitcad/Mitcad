# SPDX-License-Identifier: MIT
# The balls of a bearing joined to its rings: each touches the grooves it
# runs in along an arc on either side, wherever it lies round the axis, and
# stays a body of its own beside the rings as they were (mitcad#6209).
target_sources(test_geometry_booleans PRIVATE tests/test_join_balls_in_grooves.cpp)
add_test(NAME geometry.join_balls_in_grooves COMMAND test_geometry_booleans join_balls_in_grooves)
