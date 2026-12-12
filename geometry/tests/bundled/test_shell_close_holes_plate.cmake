# SPDX-License-Identifier: MIT
# A plate 1000 x 200 x 1 mm with three holes 0.4 across, 0.4 deep and 0.6
# apart, shelled 0.24 mm with no face removed (mitcad#4370): one valid solid
# with one void 0.52 thick and the exact volume, not "nothing can be
# hollowed"; and a 1 mm extruded spline outline with six such holes on a
# circle, whose holes fill exactly once the volumes compared are precise
# (its wall measured in sections).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_close_holes_plate.cpp)
add_test(NAME geometry.shell_close_holes_plate COMMAND test_geometry_loft_shell shell_close_holes_plate)
set_tests_properties(geometry.shell_close_holes_plate PROPERTIES TIMEOUT 300)
