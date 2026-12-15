# SPDX-License-Identifier: MIT
# A tangent fillet set's tangency weight (mitcad#4862): a block's top front
# edge rounded 3 at weights 1, 2 and 0.5, the conic between the rolling
# ball's contact lines (volume and middle point).
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_weighted_tangent.cpp)
add_test(NAME geometry.fillet_weighted_tangent COMMAND test_geometry_fillet_t_z fillet_weighted_tangent)
set_tests_properties(geometry.fillet_weighted_tangent PROPERTIES TIMEOUT 300)
