# SPDX-License-Identifier: MIT
# A body on surfaces of its own, and a collar fitted to a pipe by cutting it
# with such a copy: the two only touch, in the interference check, a join and
# both cuts (mitcad#7449).

target_sources(test_geometry_booleans PRIVATE tests/test_own_surfaces.cpp)
target_link_libraries(test_geometry_booleans PRIVATE mitcad_geometry_analysis)
add_test(NAME geometry.own_surfaces COMMAND test_geometry_booleans own_surfaces)
