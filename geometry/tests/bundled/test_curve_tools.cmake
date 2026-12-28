# SPDX-License-Identifier: MIT
# The curve tools (mitcad#1777): a growing helix on its cone, a line's
# helicoid and a cylinder meeting in one helix on the cylinder.
target_sources(test_geometry_surfaces PRIVATE tests/test_curve_tools.cpp)
add_test(NAME geometry.curve_tools COMMAND test_geometry_surfaces curve_tools)
