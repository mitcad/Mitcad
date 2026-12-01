# SPDX-License-Identifier: MIT
# A start-face chamfer on the extrusion of two adjoining sketch regions,
# the same valid body as on the one-region extrusion of that outline
# (mitcad#2858); the radius 9 arc's edge alone at 1 and 2, ending at the
# reflex corner (mitcad#2933).
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_two_region_extrude.cpp)
add_test(NAME geometry.chamfer_two_region_extrude COMMAND test_geometry_chamfer chamfer_two_region_extrude)
set_tests_properties(geometry.chamfer_two_region_extrude PROPERTIES TIMEOUT 120)
