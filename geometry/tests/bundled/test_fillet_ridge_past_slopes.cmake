# SPDX-License-Identifier: MIT
# A ridge rounded with a ball wider than both of its slopes, which go on
# concavely into earlier roundings: the rounding tangent to the slopes
# continued, the slopes taken away whole, the earlier roundings kept and
# cutting it, the volume exact (mitcad#4033).
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_ridge_past_slopes.cpp)
add_test(NAME geometry.fillet_ridge_past_slopes COMMAND test_geometry_fillet_o_s fillet_ridge_past_slopes)
set_tests_properties(geometry.fillet_ridge_past_slopes PROPERTIES TIMEOUT 300)
