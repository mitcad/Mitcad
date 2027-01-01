# SPDX-License-Identifier: MIT
# The concave arc between two stacked offset cylinders (two round
# extrusions of 50 diameter, 20 high, the upper one centred on the lower
# one's rim; GitHub #1426, mitcad#4108) rounded at 0.5 to 20 and chamfered
# at 2 to 20: each one valid closed solid of the exact added volume, ending
# on the lower one's side grown up past the crescent's points; at 21 the
# rounding rolls on the upper top's rim and the bevel fails in words. The
# same on a second body with blunter points.
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_stacked_cylinders.cpp)
add_test(NAME geometry.fillet_stacked_cylinders COMMAND test_geometry_fillet_o_s fillet_stacked_cylinders)
set_tests_properties(geometry.fillet_stacked_cylinders PROPERTIES TIMEOUT 900)
