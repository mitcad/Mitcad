# SPDX-License-Identifier: MIT
# Sharp closed shells of the stress items' spline plate 1000 x 200 x 1 with
# a ball 0.8 across and a pad twice the wall wide on its top, and with a
# notch and a tube 0.4 across, under a 0.24 mm wall (mitcad#4466): the
# parts left solid, the void exactly the plain plate's; not "the faces that
# meet at an edge have inside walls that do not meet there".
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_spline_plate_small_parts.cpp)
# One ctest per part (mitcad#6054: together 125 to 140 s in the bundle
# checks), the ball and the pad under the test's first name. Traced
# (MITCAD_SHELL_TRACE), so that a slow step shows in the log with its time.
add_test(NAME geometry.shell_spline_plate_small_parts
  COMMAND test_geometry_loft_shell shell_spline_plate_small_parts ball_and_pad)
add_test(NAME geometry.shell_spline_plate_small_parts_tube
  COMMAND test_geometry_loft_shell shell_spline_plate_small_parts tube)
set_tests_properties(geometry.shell_spline_plate_small_parts geometry.shell_spline_plate_small_parts_tube
  PROPERTIES TIMEOUT 300 ENVIRONMENT "MITCAD_SHELL_TRACE=1")
