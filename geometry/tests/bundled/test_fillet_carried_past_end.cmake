# SPDX-License-Identifier: MIT
# A tooth's facet edge with a stem's sloped top rounded, its ends on the
# tooth's sides, the top going on over the stem past them: the rounding is
# carried on along the edge's line as far as it takes material, a sliver off
# the stem's top edge, the volume exact against a rounding built another way
# (mitcad#4266).
target_sources(test_geometry_fillet_a_e PRIVATE tests/test_fillet_carried_past_end.cpp)
add_test(NAME geometry.fillet_carried_past_end COMMAND test_geometry_fillet_a_e fillet_carried_past_end)
set_tests_properties(geometry.fillet_carried_past_end PROPERTIES TIMEOUT 300)
