# SPDX-License-Identifier: MIT
# A stored body whose hole touches its face's boundary a hair outside it,
# its loops starting with a short arc there: healed again with its wires as
# built and starting at their longest edges, a valid solid (mitcad#2929).
target_sources(test_geometry_base PRIVATE tests/test_brep_import_touching_hole.cpp)
add_test(NAME geometry.brep_import_touching_hole COMMAND test_geometry_base brep_import_touching_hole)
