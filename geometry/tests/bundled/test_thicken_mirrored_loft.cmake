# SPDX-License-Identifier: MIT
# Thicken of a loft from a trimmed surface's edge and its mirrored copy
# stitched into one sheet (mitcad#8125, GitHub mitcad/Mitcad#2151): 2 mm
# symmetric and to either side, one closed valid solid with the wall on both
# halves and at their join; past the faces' curvature refused naming a face.
target_sources(test_geometry_surfaces PRIVATE tests/test_thicken_mirrored_loft.cpp)
add_test(NAME geometry.thicken_mirrored_loft COMMAND test_geometry_surfaces thicken_mirrored_loft)
