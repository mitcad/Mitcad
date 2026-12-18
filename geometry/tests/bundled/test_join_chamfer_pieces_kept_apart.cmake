# SPDX-License-Identifier: MIT
# The join of faces on one surface leaves apart the faces a body marks as
# kept apart: pieces of one chamfer the walked faces' conversion put on one
# cone (mitcad#4927); unmarked pieces are joined as before.
target_sources(test_geometry_booleans PRIVATE tests/test_join_chamfer_pieces_kept_apart.cpp)
add_test(NAME geometry.join_chamfer_pieces_kept_apart COMMAND test_geometry_booleans join_chamfer_pieces_kept_apart)
