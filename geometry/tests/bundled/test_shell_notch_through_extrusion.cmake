# SPDX-License-Identifier: MIT
# Shell of a prism whose side is a surface of extrusion, with a notch cut
# through its whole height (mitcad#4259, OCCT port patch 4259): an elliptic
# prism and the extruded spline of mitcad#4249, the side split by the notch
# into two faces meeting at the outline's closure, shelled 10 mm inside with
# the top removed: one valid solid of the construction's volume, the cavity
# and the opening outside, the walls (the side's two faces' and the notch's
# insides among them) inside.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_notch_through_extrusion.cpp)
add_test(NAME geometry.shell_notch_through_extrusion COMMAND test_geometry_loft_shell shell_notch_through_extrusion)
set_tests_properties(geometry.shell_notch_through_extrusion PROPERTIES TIMEOUT 300)
