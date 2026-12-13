# SPDX-License-Identifier: MIT
# A cylinder, and one whose side is drafted 10 degrees, cut flat along the
# line of the side's seam from the top down to a step (mitcad#4417): the
# Cut leaves no edge closed on a face that uses it once, and the geometry
# kernel's rounding of the edge between the top and the cut face is one
# valid solid at 0.001, 1 and 3 mm; the cut beside the seam as before.
target_sources(test_geometry_booleans PRIVATE tests/test_cut_along_side_seam.cpp)
add_test(NAME geometry.cut_along_side_seam COMMAND test_geometry_booleans cut_along_side_seam)
