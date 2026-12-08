# SPDX-License-Identifier: MIT
# A wedge's full round at its exact radius (mitcad#3708, port patches 3578
# and 3708): a 60 degree wedge with rounded corners, its top face rounded
# with half its thickness, then its bottom face, and both in one fillet;
# built at that size, no note or information, the volume exact, in time.
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_wedge_full_round.cpp)
add_test(NAME geometry.fillet_wedge_full_round COMMAND test_geometry_fillet_t_z fillet_wedge_full_round)
set_tests_properties(geometry.fillet_wedge_full_round PROPERTIES TIMEOUT 300)
