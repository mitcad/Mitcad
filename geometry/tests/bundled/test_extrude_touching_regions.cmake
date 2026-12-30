# SPDX-License-Identifier: MIT
# Regions that share pieces of the sketch's curves, extruded up to a ball,
# from its face, from a slanting plane and to two sides: the body the region
# of their outline gives, which drafts as that body does; and each region's
# own end where an object ends one before the other (mitcad#7819).
target_sources(test_geometry_booleans PRIVATE tests/test_extrude_touching_regions.cpp)
add_test(NAME geometry.extrude_touching_regions COMMAND test_geometry_booleans extrude_touching_regions)
set_tests_properties(geometry.extrude_touching_regions PROPERTIES TIMEOUT 100)
