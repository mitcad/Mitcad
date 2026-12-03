# SPDX-License-Identifier: MIT
# A ring's outer top rim rounded wider than the strip left beside it by
# the hole's rounded rim: the ball rolls off the strip, over the earlier
# rounding, and comes to rest on the hole's wall, the strip and the earlier
# rounding taken away whole, the volume exact (mitcad#3106).
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_rolled_past_strip.cpp)
add_test(NAME geometry.fillet_rolled_past_strip COMMAND test_geometry_fillet_o_s fillet_rolled_past_strip)
set_tests_properties(geometry.fillet_rolled_past_strip PROPERTIES TIMEOUT 300)
