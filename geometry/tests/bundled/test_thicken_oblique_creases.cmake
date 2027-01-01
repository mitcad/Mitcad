# SPDX-License-Identifier: MIT
# Thicken of a sheet whose free edges cross its sharp creases at an angle
# (mitcad#8161): the reported band round a box, and one with a curved face, to
# one side and symmetric, with no fin past the band's outline at a crease; two
# bands of a die formed transition, their crease fading out, symmetric.
target_sources(test_geometry_surfaces PRIVATE tests/test_thicken_oblique_creases.cpp)
add_test(NAME geometry.thicken_oblique_creases COMMAND test_geometry_surfaces thicken_oblique_creases)
