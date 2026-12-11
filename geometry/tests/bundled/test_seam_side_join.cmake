# SPDX-License-Identifier: MIT
# Pieces of one cylinder that meet on its seam joined into one face
# (mitcad#2930).
target_sources(test_geometry_booleans PRIVATE tests/test_seam_side_join.cpp)
add_test(NAME geometry.seam_side_join COMMAND test_geometry_booleans seam_side_join)
