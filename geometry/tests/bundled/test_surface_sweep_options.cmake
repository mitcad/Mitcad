# SPDX-License-Identifier: MIT
# Surface Sweep of curves with a sweep's options (mitcad#6975): a guide rail,
# a second rail, guide surfaces, a twist, a taper and an end scale, of open
# and closed chains; a taper of open chains round corners of the path
# (mitcad#7216); the taper's refusals; no options, as before.
target_sources(test_geometry_surfaces PRIVATE tests/test_surface_sweep_options.cpp)
add_test(NAME geometry.surface_sweep_options COMMAND test_geometry_surfaces surface_sweep_options)
set_tests_properties(geometry.surface_sweep_options PROPERTIES TIMEOUT 300)
