# SPDX-License-Identifier: MIT
# The G2 cross-section of two quartic spans (mitcad#3878): a block's top
# front edge rounded 3 with curvature continuity at tangency weights 1 and
# 2, the volumes of the stored roundings of the reported design.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_g2_two_span.cpp)
add_test(NAME geometry.fillet_g2_two_span COMMAND test_geometry_fillet_f_n fillet_g2_two_span)
set_tests_properties(geometry.fillet_g2_two_span PROPERTIES TIMEOUT 300)
