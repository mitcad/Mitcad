# SPDX-License-Identifier: MIT
# The join of faces on one surface takes two faces on planes for one where
# each face lies within 1e-6 mm of the other's plane over its bounds,
# whatever the angle between the planes, and leaves them apart where one
# face's far end lies further off (mitcad#5727). Sides of two sketch
# curves also need their planes within 1e-9 rad (mitcad#5840).
target_sources(test_geometry_booleans PRIVATE tests/test_join_planes_over_faces.cpp)
add_test(NAME geometry.join_planes_over_faces COMMAND test_geometry_booleans join_planes_over_faces)
