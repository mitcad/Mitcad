# SPDX-License-Identifier: MIT
# A hole's mouth in a valley rounded and chamfered wherever the hole's seam
# lies, with the port's patch 7268 (mitcad#7268).
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_dressup_seam_round_a_mouth.cpp)
add_test(NAME geometry.dressup_seam_round_a_mouth
         COMMAND test_geometry_fillet_f_n dressup_seam_round_a_mouth)
set_tests_properties(geometry.dressup_seam_round_a_mouth PROPERTIES TIMEOUT 120)
