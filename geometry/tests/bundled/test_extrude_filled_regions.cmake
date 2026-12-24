# SPDX-License-Identifier: MIT
# A plate extruded together with the text drawn on it (mitcad#6080): regions
# that fill each other's holes are swept as one, the body and its names the
# plate's; a hole nothing fills stays; a side up to a plane parallel to its
# profile is the side by the distance to it.
target_sources(test_geometry_booleans PRIVATE tests/test_extrude_filled_regions.cpp)
add_test(NAME geometry.extrude_filled_regions COMMAND test_geometry_booleans extrude_filled_regions)
set_tests_properties(geometry.extrude_filled_regions PROPERTIES TIMEOUT 300)
