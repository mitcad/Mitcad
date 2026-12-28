# SPDX-License-Identifier: MIT
# A block's upright corner edge and that of the pad leaning out on it,
# rounded with one radius: over the concave crease between them the two
# cylinders run on to each other and meet on the ellipse where they cross,
# with no patch between them (mitcad#6526).
target_sources(test_geometry_fillet_a_e PRIVATE tests/test_fillet_crease_mitre.cpp)
add_test(NAME geometry.fillet_crease_mitre COMMAND test_geometry_fillet_a_e fillet_crease_mitre)
set_tests_properties(geometry.fillet_crease_mitre PROPERTIES TIMEOUT 300)
