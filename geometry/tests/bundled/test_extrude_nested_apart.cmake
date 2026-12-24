# SPDX-License-Identifier: MIT
# Extrusions of nested profiles (mitcad#5889): an extrusion's parts with
# walls along its direction alone are grouped for the fuse by their edges'
# boxes, so nested regions apart from each other (an outline round islands
# in its holes) stay apart without the fuse, with the names each region
# alone gives, while touching ones, nested too, are still fused; with a
# taper the boxes alone group them.
target_sources(test_geometry_booleans PRIVATE tests/test_extrude_nested_apart.cpp)
add_test(NAME geometry.extrude_nested_apart COMMAND test_geometry_booleans extrude_nested_apart)
set_tests_properties(geometry.extrude_nested_apart PROPERTIES TIMEOUT 300)
