# SPDX-License-Identifier: MIT
# Tapered surface extrusions of curves (mitcad#6980): a spline's wall to its
# offset, a line's plane and an arc's cone, two sides with tapers of their
# own, corners, closed curves as a profile's walls, a slanted direction, a
# curve out of a plane, and the refusals in words.
target_sources(test_geometry_surfaces PRIVATE tests/test_leaning_sheet.cpp)
add_test(NAME geometry.leaning_sheet COMMAND test_geometry_surfaces leaning_sheet)
set_tests_properties(geometry.leaning_sheet PROPERTIES TIMEOUT 100)
