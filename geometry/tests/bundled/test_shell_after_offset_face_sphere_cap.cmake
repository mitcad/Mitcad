# SPDX-License-Identifier: MIT
# Shell after Offset Face of a sphere's flat cap with a turned pad near its
# edge, at walls other than half the pad's width (mitcad#5269): the pad's
# sides run down past the moved cap's edge onto the sphere.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_after_offset_face_sphere_cap.cpp)
add_test(NAME geometry.shell_after_offset_face_sphere_cap COMMAND test_geometry_loft_shell shell_after_offset_face_sphere_cap)
set_tests_properties(geometry.shell_after_offset_face_sphere_cap PROPERTIES TIMEOUT 300)
