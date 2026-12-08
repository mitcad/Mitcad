# SPDX-License-Identifier: MIT
# An extruded arm's sides and rounded tip drafted about its sloped split
# face, with the controls and the sloped pocket; faces the draft cannot tilt
# refused in words (mitcad#3597, port patch 3597).
target_sources(test_geometry_loft_shell PRIVATE tests/test_draft_about_sloped_top.cpp)
add_test(NAME geometry.draft_about_sloped_top COMMAND test_geometry_loft_shell draft_about_sloped_top)
set_tests_properties(geometry.draft_about_sloped_top PROPERTIES TIMEOUT 300)
