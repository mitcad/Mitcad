# SPDX-License-Identifier: MIT
# A sweep's end cap tangent to a rod along a line, the rod 5.9 µm through
# the cap's plane, joined within the import's tolerance: the line, not a
# strip of the cap (mitcad#4392).
target_sources(test_geometry_booleans PRIVATE tests/test_tangent_cap_join.cpp)
add_test(NAME geometry.tangent_cap_join COMMAND test_geometry_booleans tangent_cap_join)
