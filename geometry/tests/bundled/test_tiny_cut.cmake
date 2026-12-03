# SPDX-License-Identifier: MIT
# A tiny real cut is a cut (mitcad#2969): a box cutting a cap 0.00025 mm
# high off a sphere 1000 mm across changes the sphere (a flat 1 mm across),
# though the volume it removes is 2e-13 of the sphere's; a block standing on
# the flat, or missing the sphere inside its box, still leaves it alone, and
# a pin 0.0001 mm deep into the flat cuts a pocket.
target_sources(test_geometry_booleans PRIVATE tests/test_tiny_cut.cpp)
add_test(NAME geometry.tiny_cut COMMAND test_geometry_booleans tiny_cut)
