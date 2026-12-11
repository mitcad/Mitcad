# SPDX-License-Identifier: MIT
# A stored body with a face on a vertex blend stored without its surface: the
# builder makes it last, as a plate through its edges turned the way the faces
# beside it run, a valid solid in either sense of the face (mitcad#3992).
target_sources(test_geometry_base PRIVATE tests/test_brep_import_vertex_blend.cpp)
add_test(NAME geometry.brep_import_vertex_blend COMMAND test_geometry_base brep_import_vertex_blend)
