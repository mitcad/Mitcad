# SPDX-License-Identifier: MIT
# Sharp closed shell of the stress items' spline plate 1000 x 200 x 1 with
# a ball 0.8 across and a pad twice the wall wide on its top, under a
# 0.24 mm wall (mitcad#4466): the parts left solid, the void exactly the
# plain plate's; not "the faces that meet at an edge have inside walls that
# do not meet there". Traced (MITCAD_SHELL_TRACE), so that a slow step shows
# in the log with its time.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_spline_plate_small_parts.cpp)
add_test(NAME geometry.shell_spline_plate_small_parts
  COMMAND test_geometry_loft_shell shell_spline_plate_small_parts)
set_tests_properties(geometry.shell_spline_plate_small_parts
  PROPERTIES TIMEOUT 300 ENVIRONMENT "MITCAD_SHELL_TRACE=1")
