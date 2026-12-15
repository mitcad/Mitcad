# SPDX-License-Identifier: MIT
# The join of faces on one surface joins the pieces of one face an
# operation made on B-spline surfaces of their own that go on from one
# another along v (mitcad#4936); rounding faces only, a modelled thread's
# pieces stay apart (mitcad#5037).
target_sources(test_geometry_booleans PRIVATE tests/test_join_spline_rounding_pieces.cpp)
add_test(NAME geometry.join_spline_rounding_pieces COMMAND test_geometry_booleans join_spline_rounding_pieces)
