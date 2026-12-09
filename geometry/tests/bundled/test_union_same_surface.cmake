# SPDX-License-Identifier: MIT
# The shared union joins faces of one surface that OCCT's exact face merge
# leaves apart, keeping their names, and keeps real creases (mitcad#3825).
target_sources(test_geometry_booleans PRIVATE tests/test_union_same_surface.cpp)
add_test(NAME geometry.union_same_surface COMMAND test_geometry_booleans union_same_surface)
