# SPDX-License-Identifier: MIT
# A rounding and a bevel at a wall's foot over a row of countersunk holes
# beside it, one edge and both, and a rounding whose wall goes on only
# partly into a round face (GitHub #1886, mitcad#6249): one valid solid
# without a note, the dressup in as many pieces as the holes leave, the
# volume added exact.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_over_countersinks.cpp)
add_test(NAME geometry.fillet_over_countersinks COMMAND test_geometry_fillet_f_n fillet_over_countersinks)
set_tests_properties(geometry.fillet_over_countersinks PROPERTIES TIMEOUT 100)
