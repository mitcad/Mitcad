# SPDX-License-Identifier: MIT
# A stored body with a face stored the other way round from its neighbours:
# healed again with the faces of each shell oriented alike, a valid solid of
# its own volume (mitcad#5204).
target_sources(test_geometry_base PRIVATE tests/test_brep_import_misoriented_face.cpp)
add_test(NAME geometry.brep_import_misoriented_face COMMAND test_geometry_base brep_import_misoriented_face)
