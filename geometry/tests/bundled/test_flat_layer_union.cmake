# SPDX-License-Identifier: MIT
# Flat layers united in their plane (mitcad#5994): a board's copper of pads,
# slanted tracks, a drilled pad half crossed by a track and pads meeting
# along a side, united in the plane into the same material and islands as
# the union of the solids; a zone whose hole hangs on its outline by a cut
# of no width, and a pour in pieces with pads in its clearances, as a
# reported board's top copper has them; a track far shorter than wide in a
# bend, its round end leaving the next track's side at a tangent, and a ring
# of short tracks with one a nanometre long, alone and inside a pour; what
# is no straight prism through the layer refused.
target_sources(test_geometry_booleans PRIVATE tests/test_flat_layer_union.cpp)
add_test(NAME geometry.flat_layer_union COMMAND test_geometry_booleans flat_layer_union)
set_tests_properties(geometry.flat_layer_union PROPERTIES TIMEOUT 300)
