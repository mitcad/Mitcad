# SPDX-License-Identifier: MIT
# A hole's mouth in a slight straight valley chamfered at once, and a slot's
# round end there rounded, with the port's patch 7267 (mitcad#7267).
target_sources(test_geometry_chamfer PRIVATE tests/test_dressup_in_slight_straight_valley.cpp)
add_test(NAME geometry.dressup_in_slight_straight_valley
         COMMAND test_geometry_chamfer dressup_in_slight_straight_valley)
set_tests_properties(geometry.dressup_in_slight_straight_valley PROPERTIES TIMEOUT 120)
