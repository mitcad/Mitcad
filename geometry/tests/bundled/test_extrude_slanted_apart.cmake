# SPDX-License-Identifier: MIT
# Extrusions of slanting outlines apart from each other (mitcad#6127): an
# extrusion's parts are grouped for the fuse by the distance of their
# straight edges, not by the edges' boxes alone, so slanting outlines beside
# each other stay apart with the names each alone gives; and the join of
# faces on one surface works on the parts that hold such faces, with the
# result of the join over the whole body.
target_sources(test_geometry_booleans PRIVATE tests/test_extrude_slanted_apart.cpp)
add_test(NAME geometry.extrude_slanted_apart COMMAND test_geometry_booleans extrude_slanted_apart)
set_tests_properties(geometry.extrude_slanted_apart PROPERTIES TIMEOUT 300)
