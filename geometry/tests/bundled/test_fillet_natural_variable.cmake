# SPDX-License-Identifier: MIT
# The natural law of a variable radius fillet (mitcad#3687): a block's top
# front edge rounded 5, 6 a quarter along and 10, from either end, by the
# natural cubic spline of the radii; straight without mid radii.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_natural_variable.cpp)
add_test(NAME geometry.fillet_natural_variable COMMAND test_geometry_fillet_f_n fillet_natural_variable)
set_tests_properties(geometry.fillet_natural_variable PROPERTIES TIMEOUT 300)
