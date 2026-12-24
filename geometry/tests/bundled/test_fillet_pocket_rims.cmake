# SPDX-License-Identifier: MIT
# A block's two long top edges rounded where an oval pocket beside each
# lies closer to it than the rounding is wide (GitHub #635, mitcad#2365):
# pockets mirrored about the middle plane and turned half a turn, at 2.5
# and 4 mm; each edge alone, both in one set and in two. Each edge rounds
# the way the other does (the material, point by point, each other's
# image) or both fail in words; one valid closed solid each. `--probe`
# prints the faces and the kernel's fillet alone. The roundings take about
# 0.1 s each; the time was the comparison of the points (mitcad#5996: 158 s
# in a bundle check, nearly all of it the radius-4 comparisons), which now
# looks only at those a rounding can have changed, one line per row of the
# grid, and classifies singly only those the lines leave open.
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_pocket_rims.cpp)
add_test(NAME geometry.fillet_pocket_rims COMMAND test_geometry_fillet_o_s fillet_pocket_rims)
set_tests_properties(geometry.fillet_pocket_rims PROPERTIES TIMEOUT 900)
