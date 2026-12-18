# SPDX-License-Identifier: MIT
# A smooth U-shaped pocket of Bézier pieces whose outline closes with a jog
# 2e-5 mm long: its rim rounded (0.4 and 1) and bevelled (0.4) whole with
# Tangent Chain on, and a rounding of 4, wider than the tongue's end, failing
# in words that name the radius that fits (mitcad#5169).
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_pocket_rim_jog.cpp)
add_test(NAME geometry.fillet_pocket_rim_jog COMMAND test_geometry_fillet_o_s fillet_pocket_rim_jog)
set_tests_properties(geometry.fillet_pocket_rim_jog PROPERTIES TIMEOUT 900)
