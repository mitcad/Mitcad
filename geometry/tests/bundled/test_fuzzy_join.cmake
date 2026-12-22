# SPDX-License-Identifier: MIT
# A join started with a fuzzy value, without the face merge, for a tool
# whose faces lie on the body's only within it (fuzzy_first_join, mitcad#5777).
target_sources(test_geometry_booleans PRIVATE tests/test_fuzzy_join.cpp)
add_test(NAME geometry.fuzzy_join COMMAND test_geometry_booleans fuzzy_join)
