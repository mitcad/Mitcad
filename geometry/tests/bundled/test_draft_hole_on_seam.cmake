# SPDX-License-Identifier: MIT
# A draft of an extruded spline side that a hole breaks out through at the
# outline's closing point, rebuilt from a stress-corpus design: built, or
# refused saying in words that the hole's edge runs along the side's seam
# (mitcad#3724).
target_sources(test_geometry_loft_shell PRIVATE tests/test_draft_hole_on_seam.cpp)
add_test(NAME geometry.draft_hole_on_seam COMMAND test_geometry_loft_shell draft_hole_on_seam)
set_tests_properties(geometry.draft_hole_on_seam PROPERTIES TIMEOUT 300)
