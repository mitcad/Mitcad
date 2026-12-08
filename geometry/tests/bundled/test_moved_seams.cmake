# SPDX-License-Identifier: MIT
# Joins and cuts whose tool lies on a face of revolution across the face's
# seam (mitcad#3678, GitHub mitcad/Mitcad#1264): a rib or pocket on a
# revolved spline vase turned onto the side's seam, and four ribs joined at
# once, each one valid solid of the volumes added or taken, as a quarter
# turn from the seam.
target_sources(test_geometry_booleans PRIVATE tests/test_moved_seams.cpp)
add_test(NAME geometry.moved_seams COMMAND test_geometry_booleans moved_seams)
set_tests_properties(geometry.moved_seams PROPERTIES TIMEOUT 300)
