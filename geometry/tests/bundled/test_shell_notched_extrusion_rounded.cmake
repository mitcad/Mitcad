# SPDX-License-Identifier: MIT
# Shell, Rounded, of a prism whose side is a surface of extrusion, notched at
# its top (mitcad#4260, OCCT port patch 4260): an elliptic prism and the
# extruded spline of mitcad#4249, a notch flush with the top, shelled 10 mm
# inside with arc joins and the top removed, the cavity recovery refused: the
# kernel's wall is one valid solid, the cavity and the opening outside, the
# walls (the notch's inside among them) inside.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_notched_extrusion_rounded.cpp)
add_test(NAME geometry.shell_notched_extrusion_rounded COMMAND test_geometry_loft_shell shell_notched_extrusion_rounded)
set_tests_properties(geometry.shell_notched_extrusion_rounded PROPERTIES TIMEOUT 300)
