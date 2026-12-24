# SPDX-License-Identifier: MIT
# A rounding wider than a bend inside a free-form wall refused right after
# the geometry kernel's own tries, none of the ways round a failure tried
# (mitcad#6054); low walls and corners that are cylinders left to those ways.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_fold_refused_at_once.cpp)
add_test(NAME geometry.fillet_fold_refused_at_once COMMAND test_geometry_fillet_f_n fillet_fold_refused_at_once)
set_tests_properties(geometry.fillet_fold_refused_at_once PROPERTIES TIMEOUT 600)
