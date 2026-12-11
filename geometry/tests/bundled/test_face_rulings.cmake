# SPDX-License-Identifier: MIT
# How faces are made of straight lines, for sketches on general cones and
# cylinders (mitcad#4290): a loft from an arc to a point is a general cone,
# a loft between two half ellipses one moved along a slant a general
# cylinder, a bulging loft bent and a loft between skew lines twisted; a
# region raised and sunk on the general cone, a band between two lines.
target_sources(test_geometry_surfaces PRIVATE tests/test_face_rulings.cpp)
add_test(NAME geometry.face_rulings COMMAND test_geometry_surfaces face_rulings)
set_tests_properties(geometry.face_rulings PROPERTIES TIMEOUT 300)
