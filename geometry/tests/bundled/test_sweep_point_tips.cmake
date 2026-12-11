# SPDX-License-Identifier: MIT
# Points as a sweep's profiles (mitcad#4115): a 10 mm circle at the middle
# of a 100 mm arc swept to a point at each end is one valid solid with its
# tips on the arc's ends within 0.01 mm; also a twisted square, the
# parallel orientation, a point at one end only and the profile at the
# arc's start; a point off the end, at the profile's end and a profile with
# a hole are refused in words; the loft of the start point, the circle and
# the end point along the arc builds one valid solid with both tips. (In
# the base bundle: the sweeps' loft_shell bundle is past its size.)
target_sources(test_geometry_base PRIVATE tests/test_sweep_point_tips.cpp)
add_test(NAME geometry.sweep_point_tips COMMAND test_geometry_base sweep_point_tips)
set_tests_properties(geometry.sweep_point_tips PROPERTIES TIMEOUT 300)
