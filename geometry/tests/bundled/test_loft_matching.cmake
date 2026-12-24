# SPDX-License-Identifier: MIT
# A loft's matching points, inner sections crossed at right angles and
# connection lines (mitcad#4669): two squares lofted as they are and a
# quarter turn apart by matching points, a circle matched at a side of a
# square, three circles crossed at right angles at the middle one (free and
# with an end condition); the refusals in words. Open chains matched with
# one and with two matches, a ruled loft through three sections (open and
# closed), a hollow loft and Keep Opening, and an inner section crossed at
# right angles along rails (mitcad#6198). Smooth lofts round a ring, closed
# and open, matched at one, two and three points, and one along rails
# (mitcad#6357).
target_sources(test_geometry_surfaces PRIVATE tests/test_loft_matching.cpp)
add_test(NAME geometry.loft_matching COMMAND test_geometry_surfaces loft_matching)
set_tests_properties(geometry.loft_matching PROPERTIES TIMEOUT 300)
