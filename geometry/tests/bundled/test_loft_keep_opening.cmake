# SPDX-License-Identifier: MIT
# Keep Opening (mitcad#5928): a rectangular tube split in two, the upper
# half turned 28 degrees about the outer edge the split faces share, lofted
# between the two faces with their opening kept: free ends, a Tangent end
# at either face, the sections in either order and the turn changed to 40
# degrees each make one valid hollow solid of the expected volume (the
# faces' shape scaled from the shared edge all along), no face along the
# shared edge, the passage open and the walls tangent to the turned half's
# walls; without the option the loft is filled as before and the source
# bodies stay as they are; other sections and ends are refused in words.
# In the booleans bundle (the opening is cut out of the outside), as
# geometry.loft_hollow.
target_sources(test_geometry_booleans PRIVATE tests/test_loft_keep_opening.cpp)
add_test(NAME geometry.loft_keep_opening COMMAND test_geometry_booleans loft_keep_opening)
set_tests_properties(geometry.loft_keep_opening PROPERTIES TIMEOUT 300)
