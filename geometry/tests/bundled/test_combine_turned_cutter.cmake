# SPDX-License-Identifier: MIT
# A cutter turned into place by Move cuts a block with a hole across it, as a
# box built there does, and touches nothing on its face or apart; the overlap
# proof sees a small crossing of large faces (mitcad#4589).
target_sources(test_geometry_booleans PRIVATE tests/test_combine_turned_cutter.cpp)
add_test(NAME geometry.combine_turned_cutter COMMAND test_geometry_booleans combine_turned_cutter)
