# SPDX-License-Identifier: MIT
# A walked face taken as a sphere keeps its poles off the face, and a
# degenerated side of the walked face where the sphere is regular is taken
# out (canonical_walked, mitcad#5099): a full round's corner, a quarter
# sphere between two cylinders, converted and valid.
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_walked_sphere_poles.cpp)
add_test(NAME geometry.fillet_walked_sphere_poles COMMAND test_geometry_fillet_t_z fillet_walked_sphere_poles)
set_tests_properties(geometry.fillet_walked_sphere_poles PROPERTIES TIMEOUT 300)
