# SPDX-License-Identifier: MIT
# The pieces of an extruded spline's side joined onto the extrusion of
# their joined curve keep their edges' continuities, a G1 edge with the
# side beside them among them (mitcad#5401).
target_sources(test_geometry_booleans PRIVATE tests/test_join_extrusion_pieces_continuity.cpp)
add_test(NAME geometry.join_extrusion_pieces_continuity COMMAND test_geometry_booleans join_extrusion_pieces_continuity)
