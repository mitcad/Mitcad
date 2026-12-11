# SPDX-License-Identifier: MIT
# An extruded spline's side in one face where two sketch regions split the
# spline between them (mitcad#2930).
target_sources(test_geometry_booleans PRIVATE tests/test_spline_side_join.cpp)
add_test(NAME geometry.spline_side_join COMMAND test_geometry_booleans spline_side_join)
