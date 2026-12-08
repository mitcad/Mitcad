# SPDX-License-Identifier: MIT
# The face merge after a local cut joins only the groups of faces on one
# surface that hold a face the cut changed, and leaves the others as they
# are (mitcad#3628).
target_sources(test_geometry_booleans PRIVATE tests/test_join_near_change.cpp)
add_test(NAME geometry.join_near_change COMMAND test_geometry_booleans join_near_change)
