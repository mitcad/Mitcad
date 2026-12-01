# SPDX-License-Identifier: MIT
# The C++ tests' time scale of a slower machine (mitcad#2683): the helper
# with MITCAD_TEST_TIME_SCALE unset and set to 3.
target_sources(test_core_bridge PRIVATE tests/test_time_scale.cpp)
add_test(NAME core.test_time_scale COMMAND test_core_bridge time_scale 1)
set_tests_properties(core.test_time_scale PROPERTIES ENVIRONMENT_MODIFICATION "MITCAD_TEST_TIME_SCALE=unset:")
add_test(NAME core.test_time_scale_set COMMAND test_core_bridge time_scale 3)
set_tests_properties(core.test_time_scale_set PROPERTIES ENVIRONMENT "MITCAD_TEST_TIME_SCALE=3")
