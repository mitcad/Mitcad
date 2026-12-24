# SPDX-License-Identifier: MIT
# The types of faces' surfaces (mitcad#5960): a box's, cylinder's, cone's,
# sphere's and torus' faces their own; a half cylinder converted to
# B-splines told as a cylinder and planes on splines; a free-form patch a
# spline; a revolution, an extrusion and an offset keeping their types; a
# body's faces in its face order; the kernel's words.
target_sources(test_geometry_base PRIVATE tests/test_surface_type.cpp)
add_test(NAME geometry.surface_type COMMAND test_geometry_base surface_type)
set_tests_properties(geometry.surface_type PROPERTIES TIMEOUT 300)
