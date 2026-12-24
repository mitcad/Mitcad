# SPDX-License-Identifier: MIT
# Move Face and Offset Face of a block's end past the tangent edge where the
# curved face the block stands on runs into a flat face (mitcad#5838): short
# of the edge the block's foot follows the curved face as before; past it
# the block meets the flat face or the move is refused in words, never the
# curved face carried on past its edge.
target_sources(test_geometry_booleans PRIVATE tests/test_move_faces_past_tangent_edge.cpp)
add_test(NAME geometry.move_faces_past_tangent_edge COMMAND test_geometry_booleans move_faces_past_tangent_edge)
set_tests_properties(geometry.move_faces_past_tangent_edge PROPERTIES TIMEOUT 300)
