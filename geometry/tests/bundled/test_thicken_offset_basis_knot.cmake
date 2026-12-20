# SPDX-License-Identifier: MIT
# A symmetric Thicken of a sheet whose B-spline has an inner knot of the
# degree less one although it is smooth across it (mitcad#5672): a
# bicubic patch with a knot inserted twice thickened 2 mm symmetric and to
# one side, each one valid solid of the sheet's area times the thickness.
target_sources(test_geometry_surfaces PRIVATE tests/test_thicken_offset_basis_knot.cpp)
add_test(NAME geometry.thicken_offset_basis_knot COMMAND test_geometry_surfaces thicken_offset_basis_knot)
