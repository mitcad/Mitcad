# SPDX-License-Identifier: MIT
# Boundary Surface networks through an arc of about 160 degrees whose outer
# curve meets a face with G1 and G2 (mitcad#7052): built, on their curves
# within 0.001 mm and meeting the face; a rational surface that cannot be
# made polynomial within a tolerance is refused in words of its own.
target_sources(test_geometry_surfaces PRIVATE tests/test_boundary_face_long_arc.cpp)
add_test(NAME geometry.boundary_face_long_arc COMMAND test_geometry_surfaces boundary_face_long_arc)
