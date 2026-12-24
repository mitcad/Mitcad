# SPDX-License-Identifier: MIT
# Two shapes that meet where no other comes tell alone, by OCCT's
# intersection at a fuzzy value, that a union of all at it is wrong
# (mitcad#6112): a ring of six wrapped plates, and a slot whose edges meet
# through another block's edge.
target_sources(test_geometry_booleans PRIVATE tests/test_union_seam_tells.cpp)
add_test(NAME geometry.union_seam_tells COMMAND test_geometry_booleans union_seam_tells)
set_tests_properties(geometry.union_seam_tells PROPERTIES TIMEOUT 300)
