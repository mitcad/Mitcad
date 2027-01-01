# SPDX-License-Identifier: MIT
# The merge after a cut through the seam of a side whose surface goes on past
# the full turn: valid, everything merged but the edges at the seam (W-367).
target_sources(test_geometry_booleans PRIVATE tests/test_open_seam_merge.cpp)
add_test(NAME geometry.open_seam_merge COMMAND test_geometry_booleans open_seam_merge)
