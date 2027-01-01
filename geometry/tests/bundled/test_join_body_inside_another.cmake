# SPDX-License-Identifier: MIT
# A join of a body with one wholly inside it, close to its side or touching
# it, is the outer body alone (mitcad#8033), at 1/100, 1 and 1000 times its
# size and 100-200 m from the origin. The trace shows the path of a join that
# fails.
target_sources(test_geometry_booleans PRIVATE tests/test_join_body_inside_another.cpp)
add_test(NAME geometry.join_body_inside_another COMMAND test_geometry_booleans join_body_inside_another)
set_tests_properties(geometry.join_body_inside_another PROPERTIES ENVIRONMENT "MITCAD_BOOLEAN_TRACE=1")
