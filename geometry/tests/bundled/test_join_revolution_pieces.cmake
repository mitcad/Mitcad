# SPDX-License-Identifier: MIT
# The join of faces on one surface joins pieces of one surface of
# revolution: a mirrored half of a revolved arc fused with the half it was
# mirrored from (mitcad#4831).
target_sources(test_geometry_booleans PRIVATE tests/test_join_revolution_pieces.cpp)
add_test(NAME geometry.join_revolution_pieces COMMAND test_geometry_booleans join_revolution_pieces)
