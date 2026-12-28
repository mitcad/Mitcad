# SPDX-License-Identifier: MIT
# Roundings of the valleys where tubes meet, run on through nodes whose facets
# are narrower than the radius (mitcad#1205), and one valley's conic at
# tangency weight 2 (mitcad#6082).
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_tube_node.cpp)
add_test(NAME geometry.fillet_tube_node COMMAND test_geometry_fillet_t_z fillet_tube_node)
# (mitcad#6082) Traced, neither switch changes a result.
set_tests_properties(geometry.fillet_tube_node PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_DRESSUP_TRACE=1;MITCAD_DRESSUP_TRIES=1")
