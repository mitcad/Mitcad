# SPDX-License-Identifier: MIT
# The outline of a whole body (mitcad#8213): a stepped plate with a round end,
# a bore and a blind pocket, a cylinder from the side and at an angle, a sphere.
target_sources(test_geometry_base PRIVATE tests/test_body_outline.cpp)
add_test(NAME geometry.body_outline COMMAND test_geometry_base body_outline)
