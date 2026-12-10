# SPDX-License-Identifier: MIT
# Taper Edges (mitcad#3910): an extrusion's side leaning only the walls it
# lists, each by its own angle, the others straight; exact volumes of a
# rectangle's wedges on one side, two sides and a body face's extrusion.
target_sources(test_geometry_booleans PRIVATE tests/test_taper_edges.cpp)
add_test(NAME geometry.taper_edges COMMAND test_geometry_booleans taper_edges)
set_tests_properties(geometry.taper_edges PROPERTIES TIMEOUT 300)
