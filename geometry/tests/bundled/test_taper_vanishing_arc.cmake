# SPDX-License-Identifier: MIT
# A narrowing taper whose walls squeeze out a short arc on the way up
# (mitcad#4778, the reported tapered Extrude Cut of GitHub #1625): the draft
# leaned the walls past their meeting and did not return; the taper is now
# resolved before it. 5, 10 and 30 degrees in over 5 mm give the volumes of
# the profile's offset integrated over the height, 45 degrees is refused as
# closing the whole profile, each within the normal time. With the reported
# region's hole, whose walls meet the outline's on the way up: 5 and 10
# degrees give their volumes, 30 degrees ends in the ring's ridge 1.949 mm up.
target_sources(test_geometry_booleans PRIVATE tests/test_taper_vanishing_arc.cpp)
add_test(NAME geometry.taper_vanishing_arc COMMAND test_geometry_booleans taper_vanishing_arc)
set_tests_properties(geometry.taper_vanishing_arc PROPERTIES TIMEOUT 300)
