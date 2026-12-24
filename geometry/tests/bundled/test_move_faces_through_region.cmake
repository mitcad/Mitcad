# SPDX-License-Identifier: MIT
# Move Face and Offset Face where the body's topology changes (mitcad#3469):
# a countersunk hole cut by a flat, its round wall and chamfer moved off the
# flat (the wall whole, the flat a small face below it), and its chamfer
# offset past the round wall (the chamfer and the flat gone), each with the
# volume the reported design's file has; the offset also on the plate turned
# over (mitcad#5946: the side of the material read from how its solid holds
# each face, a location on the faces changing nothing).
target_sources(test_geometry_booleans PRIVATE tests/test_move_faces_through_region.cpp)
add_test(NAME geometry.move_faces_through_region COMMAND test_geometry_booleans move_faces_through_region)
set_tests_properties(geometry.move_faces_through_region PROPERTIES TIMEOUT 300)
