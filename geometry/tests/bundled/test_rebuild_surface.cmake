# SPDX-License-Identifier: MIT
# Rebuild Surface (mitcad#6976): a G2 blend of about 80 x 6 control points between
# two extruded splines rebuilt within 0.02 mm with far fewer, meeting both as
# before (G0, G1, G2), alone and sewn to them; a closed blend and its seam; a
# chosen degree and spans; what stays as it is and what is refused in words.
target_sources(test_geometry_surfaces PRIVATE tests/test_rebuild_surface.cpp)
add_test(NAME geometry.rebuild_surface COMMAND test_geometry_surfaces rebuild_surface)
set_tests_properties(geometry.rebuild_surface PROPERTIES TIMEOUT 300)
