# SPDX-License-Identifier: MIT
# Midsurface (mitcad#2643): a shelled box, a ribbed plate and an L bracket
# give their walls' mid-surfaces and thicknesses within 1e-6 mm; a tapered
# wall, a tube, a picked pair and the refusals.
target_sources(test_geometry_surfaces PRIVATE tests/test_midsurface.cpp)
add_test(NAME geometry.midsurface COMMAND test_geometry_surfaces midsurface)
