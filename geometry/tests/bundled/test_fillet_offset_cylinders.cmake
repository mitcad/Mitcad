# SPDX-License-Identifier: MIT
# A curved concave edge where an offset round extrusion stands on another,
# overhanging its rim (GitHub #1356, mitcad#3941): rounded by 2 and
# chamfered by 1.5 on an arc in two layouts (the lower top ending at an
# acute and at an obtuse angle, mitcad#3974) and on a B-spline outline, each
# one valid closed solid ending on the lower extrusion's side grown up past
# the rim at both ends, nothing added past the rim; too large a size builds
# or fails in words, never that the result is not a closed solid.
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_offset_cylinders.cpp)
add_test(NAME geometry.fillet_offset_cylinders COMMAND test_geometry_fillet_o_s fillet_offset_cylinders)
set_tests_properties(geometry.fillet_offset_cylinders PROPERTIES TIMEOUT 300)
