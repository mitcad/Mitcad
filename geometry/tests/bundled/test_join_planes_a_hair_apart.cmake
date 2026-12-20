# SPDX-License-Identifier: MIT
# The join of faces on one surface joins two planar pieces 0.78e-6 mm apart
# into one valid face (mitcad#5615).
target_sources(test_geometry_booleans PRIVATE tests/test_join_planes_a_hair_apart.cpp)
add_test(NAME geometry.join_planes_a_hair_apart COMMAND test_geometry_booleans join_planes_a_hair_apart)
