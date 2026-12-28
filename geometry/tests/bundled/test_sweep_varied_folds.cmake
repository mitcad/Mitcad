# SPDX-License-Identifier: MIT
# Sweeps that turn or size their profile along the path and pass through
# themselves (mitcad#7054): refused in a bend whose center the growing or
# turning profile reaches past, and at a corner too sharp for it; one solid
# from pieces where the path crosses itself, with the material shared
# counted once; clear of all that as before.
target_sources(test_geometry_base PRIVATE tests/test_sweep_varied_folds.cpp)
add_test(NAME geometry.sweep_varied_folds COMMAND test_geometry_base sweep_varied_folds)
set_tests_properties(geometry.sweep_varied_folds PROPERTIES TIMEOUT 300)
