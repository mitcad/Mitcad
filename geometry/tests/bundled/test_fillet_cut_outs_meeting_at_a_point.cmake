# SPDX-License-Identifier: MIT
# A Fillet and a Chamfer of a cut-out's corner edge that ends where two
# cut-outs meet at one point, six faces at the vertex: with Tangent Chain
# on and off, one valid solid, every face named, the volume exact
# (mitcad#4439, GitHub mitcad/Mitcad#1530).
target_sources(test_geometry_fillet_a_e PRIVATE tests/test_fillet_cut_outs_meeting_at_a_point.cpp)
add_test(NAME geometry.fillet_cut_outs_meeting_at_a_point COMMAND test_geometry_fillet_a_e fillet_cut_outs_meeting_at_a_point)
set_tests_properties(geometry.fillet_cut_outs_meeting_at_a_point PROPERTIES TIMEOUT 300)
