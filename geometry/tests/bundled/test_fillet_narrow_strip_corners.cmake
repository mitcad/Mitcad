# SPDX-License-Identifier: MIT
# Roundings wider than a narrow face, with corners (mitcad#5622): the
# reported design's eight plates at 2 (the corner rule, or a refusal in
# words with the largest radius that fits) and at 0.9; the middle line's
# drag from 0.9 to 3; the check of a result that does not close cleanly.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_narrow_strip_corners.cpp)
add_test(NAME geometry.fillet_narrow_strip_corners COMMAND test_geometry_fillet_f_n fillet_narrow_strip_corners)
set_tests_properties(geometry.fillet_narrow_strip_corners PROPERTIES TIMEOUT 600)
