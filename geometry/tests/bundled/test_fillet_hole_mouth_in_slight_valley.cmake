# SPDX-License-Identifier: MIT
# Both edges of a hole's mouth in a valley of 3 degrees rounded and chamfered
# at once, with the port's patch 7191 (mitcad#7191).
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_hole_mouth_in_slight_valley.cpp)
add_test(NAME geometry.fillet_hole_mouth_in_slight_valley
         COMMAND test_geometry_fillet_f_n fillet_hole_mouth_in_slight_valley)
set_tests_properties(geometry.fillet_hole_mouth_in_slight_valley PROPERTIES TIMEOUT 120)
