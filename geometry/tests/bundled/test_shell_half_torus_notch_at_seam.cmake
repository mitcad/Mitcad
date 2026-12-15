# SPDX-License-Identifier: MIT
# Shell (a closed void) of a half torus whose notch in the flat face's rim
# lies at the torus's seam, or crosses it, after Offset Face moved the flat
# face out (mitcad#4662), and with the notch half a turn round (mitcad#4807):
# one valid solid, the wall's volume that of the
# same body with the seam a quarter turn away.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_half_torus_notch_at_seam.cpp)
add_test(NAME geometry.shell_half_torus_notch_at_seam COMMAND test_geometry_loft_shell shell_half_torus_notch_at_seam)
set_tests_properties(geometry.shell_half_torus_notch_at_seam PROPERTIES TIMEOUT 300)
