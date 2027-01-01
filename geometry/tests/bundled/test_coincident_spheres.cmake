# SPDX-License-Identifier: MIT
# Balls that lie on each other in a boolean, each closed along another line
# (mitcad#7156): a ball with a rod patterned four times about Z leaves one
# ball trimmed by the rods, whose eight joints are rounded; Join, Cut and
# Intersect of such bodies and of a mirror image give their exact volumes.
# And a cylinder that passes beside a ball's poles, and two balls far from the
# origin (mitcad#8039).
target_sources(test_geometry_booleans PRIVATE tests/test_coincident_spheres.cpp)
add_test(NAME geometry.coincident_spheres COMMAND test_geometry_booleans coincident_spheres)
