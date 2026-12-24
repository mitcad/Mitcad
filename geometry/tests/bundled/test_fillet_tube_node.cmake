# SPDX-License-Identifier: MIT
# Roundings of the valleys where tubes meet, run on through nodes whose
# facets are narrower than the radius (mitcad#1205), also at a tangency
# weight other than 1, re-cut with the conic (mitcad#5074).
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_tube_node.cpp)
add_test(NAME geometry.fillet_tube_node COMMAND test_geometry_fillet_t_z fillet_tube_node)
# (The weighted case took 186 s in the debug build of bundle-dev-1001.)
# (mitcad#6082) Traced, neither switch changes a result: the weighted case's
# surfaces of 816 and 975 poles along say that its rounding is the whole
# body's re-cut, not the construction through the nodes, and only the trace
# says which step of that construction refused the frame.
set_tests_properties(geometry.fillet_tube_node PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_DRESSUP_TRACE=1;MITCAD_DRESSUP_TRIES=1")
