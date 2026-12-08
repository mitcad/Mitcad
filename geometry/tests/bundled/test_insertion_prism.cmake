# SPDX-License-Identifier: MIT
# Pocket Insert (mitcad#3672): transverse flat and turned hexes, an oblique
# circular projection with a hole, and the reach of a backward hook.
target_sources(test_geometry_base PRIVATE tests/test_insertion_prism.cpp)
add_test(NAME geometry.insertion_prism COMMAND test_geometry_base insertion_prism)
