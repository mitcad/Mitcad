# SPDX-License-Identifier: MIT
# A full round of closed chains at its exact radius (mitcad#3578, port
# patch 3578): a stadium plate and a box with rounded upright edges, 40
# thick, their top and bottom outlines rounded with 20; built at that size,
# no note or information, the volume exact.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_full_round_closed_chain.cpp)
add_test(NAME geometry.fillet_full_round_closed_chain COMMAND test_geometry_fillet_f_n fillet_full_round_closed_chain)
set_tests_properties(geometry.fillet_full_round_closed_chain PROPERTIES TIMEOUT 300)
