# SPDX-License-Identifier: MIT
# A union holds every shape it joins (mitcad#2053): the check of a point
# inside each input on candidates that miss inputs and on unions that hold
# them all, and the shapes that lie wholly inside others.
target_sources(test_geometry_booleans PRIVATE tests/test_join_holds_inputs.cpp)
add_test(NAME geometry.join_holds_inputs COMMAND test_geometry_booleans join_holds_inputs)
set_tests_properties(geometry.join_holds_inputs PROPERTIES TIMEOUT 600)
