# SPDX-License-Identifier: MIT
# Shell of a prism whose side is a surface of extrusion, notched at its top
# (mitcad#4257, OCCT port patch 4257): an elliptic prism and the extruded
# spline of mitcad#4249, a notch flush with the top, shelled 10 mm inside with
# the top removed: one valid solid, the kernel's own wall (which
# geometry.port.4257 compares with its construction), the cavity and the
# opening outside, the walls (the notch's inside among them) inside; a wall
# closed over a removed face's opening is refused in words
# (detail::closed_opening_error). TKMesh is for the other tests of this
# program that mesh.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_notched_extrusion.cpp)
target_link_libraries(test_geometry_loft_shell PRIVATE TKMesh)
add_test(NAME geometry.shell_notched_extrusion COMMAND test_geometry_loft_shell shell_notched_extrusion)
set_tests_properties(geometry.shell_notched_extrusion PROPERTIES TIMEOUT 300)
