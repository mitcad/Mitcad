# SPDX-License-Identifier: MIT
# The join of faces on one surface joins pieces of one cylinder whose edges'
# curves lie a period apart: a notch piece a turn on from the closed face
# round it, and a piece whose wire jumps a turn and back (mitcad#5044).
target_sources(test_geometry_booleans PRIVATE tests/test_join_pieces_a_turn_apart.cpp)
add_test(NAME geometry.join_pieces_a_turn_apart COMMAND test_geometry_booleans join_pieces_a_turn_apart)
