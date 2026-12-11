# SPDX-License-Identifier: MIT
# A profile swept along three tangent arcs, the last tighter than the
# profile is deep (its top along that arc a spindle torus built as a surface
# of revolution), cut at z = 0, shelled with the bottom open: Sharp 4 and 1
# inside and 4 outside, and Rounded 4 inside, each one valid solid of the
# kernel's volume for the body on the torus (mitcad#4048).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_spindle_sweep.cpp)
add_test(NAME geometry.shell_spindle_sweep COMMAND test_geometry_loft_shell shell_spindle_sweep)
set_tests_properties(geometry.shell_spindle_sweep PROPERTIES TIMEOUT 300
                     ENVIRONMENT "MITCAD_SHELL_TRACE=1")
