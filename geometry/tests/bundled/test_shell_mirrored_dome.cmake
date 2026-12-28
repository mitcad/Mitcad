# SPDX-License-Identifier: MIT
# Shell of a mirrored dome with a cut on each side, its edges all rounded
# (mitcad#7287), 2 mm inside with the bottom removed, Rounded and Sharp: one
# valid solid of the volume of the body less the same construction 2 mm inside;
# the cavity asked on its own ends too. The reported body ran into the
# kernel's time limit of 300 s. Traced (MITCAD_SHELL_TRACE), so that the log
# shows the step a slow run is in, with the time of each.
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_mirrored_dome.cpp)
add_test(NAME geometry.shell_mirrored_dome COMMAND test_geometry_loft_shell shell_mirrored_dome)
set_tests_properties(geometry.shell_mirrored_dome PROPERTIES TIMEOUT 120 ENVIRONMENT "MITCAD_SHELL_TRACE=1")
