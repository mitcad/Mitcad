# SPDX-License-Identifier: MIT
# A fin's end rounded along its sides up to the top, on a case of
# MITCAD_GEOMETRY_CASES, with the port's patch 1311 (mitcad#1345).
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_fin_end.cpp)
add_test(NAME geometry.fillet_fin_end COMMAND test_geometry_fillet_f_n fillet_fin_end)
set_tests_properties(geometry.fillet_fin_end PROPERTIES TIMEOUT 600)
