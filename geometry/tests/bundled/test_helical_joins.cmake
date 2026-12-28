# SPDX-License-Identifier: MIT
# The face merge of a spiral stair's slabs and treads on a shared cylinder
# (mitcad#400).
target_sources(test_geometry_booleans PRIVATE tests/test_helical_joins.cpp)
add_test(NAME geometry.helical_joins COMMAND test_geometry_booleans helical_joins)
