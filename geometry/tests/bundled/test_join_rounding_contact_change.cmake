# SPDX-License-Identifier: MIT
# The join of faces on one surface leaves two pieces of a rounding apart
# where, at an end of the edge between them, two faces of other surfaces
# meet: the rounding's contact passes onto another face there (mitcad#4542).
target_sources(test_geometry_booleans PRIVATE tests/test_join_rounding_contact_change.cpp)
add_test(NAME geometry.join_rounding_contact_change COMMAND test_geometry_booleans join_rounding_contact_change)
