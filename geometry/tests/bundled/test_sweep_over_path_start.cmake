# SPDX-License-Identifier: MIT
# Sweeps along part of a closed path that run on over the path's start point
# (mitcad#6993): plain, with a twist, with a guide rail, both ways with an
# end scale, in the parallel orientation and from a profile at the start
# itself. The start face is at the profile (sweeping both ways the caps end
# side one and side two), and the solid has the volume, the places of its
# caps and the face names of the same sweep on the path begun elsewhere.
target_sources(test_geometry_base PRIVATE tests/test_sweep_over_path_start.cpp)
add_test(NAME geometry.sweep_over_path_start COMMAND test_geometry_base sweep_over_path_start)
set_tests_properties(geometry.sweep_over_path_start PROPERTIES TIMEOUT 100)
