# SPDX-License-Identifier: MIT
# The stress items' spline plate 1000 x 200 x 1 with a 0.48 notch on the
# outer edge of its top, and with a hole at the top's centre, shelled 0.24 mm
# with no face removed (mitcad#4424, OCCT port patch 4424): one valid solid
# with one void, the void under the notch's grown walls and floor, the notch
# open; not "the offset faces do not close up".
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_closed_void_notched_plate.cpp)
add_test(NAME geometry.shell_closed_void_notched_plate COMMAND test_geometry_loft_shell shell_closed_void_notched_plate)
set_tests_properties(geometry.shell_closed_void_notched_plate PROPERTIES TIMEOUT 300)
