# SPDX-License-Identifier: MIT
# A rounding that ends at a step narrower than its reach rolls on past the
# step's plane as the kernel builds it (port patch 4931) and is not ended
# on that plane (mitcad#5102); beside a wall that runs on along the step it
# ends on the plane as before (GitHub #722). A rounding whose ball rides on a
# narrow side's far edge goes on over the step (port patch 6216, mitcad#6216).
target_sources(test_geometry_fillet_a_e PRIVATE tests/test_fillet_end_past_narrow_step.cpp)
add_test(NAME geometry.fillet_end_past_narrow_step COMMAND test_geometry_fillet_a_e fillet_end_past_narrow_step)
set_tests_properties(geometry.fillet_end_past_narrow_step PROPERTIES TIMEOUT 300)
