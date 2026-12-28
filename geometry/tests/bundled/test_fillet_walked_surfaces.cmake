# SPDX-License-Identifier: MIT
# The faces a fillet walked taken as the torus they lie on within the walk's
# tolerance (canonical_walked, mitcad#4834): a torus quarter's B-spline
# 5e-5 off it, and a rim between a cylinder and a groove about its axis
# rounded as one torus face; a ring's rim bevelled as one cone face whose
# edges are a line and circles, its faces closing the volume (mitcad#4927).
target_sources(test_geometry_fillet_t_z PRIVATE tests/test_fillet_walked_surfaces.cpp)
add_test(NAME geometry.fillet_walked_surfaces COMMAND test_geometry_fillet_t_z fillet_walked_surfaces)
# (The trace says why a walked face was left a B-spline.)
set_tests_properties(geometry.fillet_walked_surfaces PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_DRESSUP_TRACE=1")
