# SPDX-License-Identifier: MIT
# A plate 1 mm thick with a closed spline outline 1000 across, a notch and
# six holes 0.4 across and 0.4 deep in a circular pattern of radius 0.6,
# shelled 0.24 mm with no face removed (mitcad#4394): one valid solid with
# one void, every hole filled for the cavity (the fill check measuring the
# volumes where the shapes differ, not the spline-bounded body's whole
# volume), the wall measured in sections.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_spline_plate_holes.cpp)
add_test(NAME geometry.shell_spline_plate_holes COMMAND test_geometry_loft_shell shell_spline_plate_holes)
set_tests_properties(geometry.shell_spline_plate_holes PROPERTIES TIMEOUT 300)
