# SPDX-License-Identifier: MIT
# The crest's edges of a thread that stands on a flat step rounded and
# chamfered, with the port's patch 7980 (mitcad#7980).
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_dressup_ends_on_a_threads_step.cpp)
add_test(NAME geometry.dressup_ends_on_a_threads_step
         COMMAND test_geometry_fillet_f_n dressup_ends_on_a_threads_step)
set_tests_properties(geometry.dressup_ends_on_a_threads_step PROPERTIES TIMEOUT 120)
