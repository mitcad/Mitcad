# SPDX-License-Identifier: MIT
# Extend by a negative distance and up to an object (mitcad#3666): strips
# taken off planes, a trimmed plane, an L, a disc, a half cylinder and the
# opening of walls; planes, the half cylinder and the walls extended up to
# lines, a box's faces, planes and a circle; setbacks and targets refused
# in words; a square end above and exactly on a face's vertex and an
# ellipse lying on a cylinder's continuation (mitcad#3735).
target_sources(test_geometry_surfaces PRIVATE tests/test_extend_setback_to.cpp)
add_test(NAME geometry.extend_setback_to COMMAND test_geometry_surfaces extend_setback_to)
