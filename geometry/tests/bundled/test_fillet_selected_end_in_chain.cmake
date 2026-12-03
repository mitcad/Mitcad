# SPDX-License-Identifier: MIT
# A rounding of one edge, Tangent Chain off, ending where its edge runs on
# smoothly into a rounded corner, cut by the corner's rounding (port patch
# 2972, mitcad#2972); and the acid tests' corner cascade bottom, a bevel of
# 0.00002 and a rounding of 0.000025 1 m from the origin.
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_selected_end_in_chain.cpp)
add_test(NAME geometry.fillet_selected_end_in_chain COMMAND test_geometry_fillet_o_s fillet_selected_end_in_chain)
set_tests_properties(geometry.fillet_selected_end_in_chain PROPERTIES TIMEOUT 300)
