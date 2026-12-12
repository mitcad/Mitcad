# SPDX-License-Identifier: MIT
# The profile offset of a small circle (mitcad#4364, OCCT port patch 4364):
# the reporter's circle of diameter 1 offset inward and outward as a circle,
# an inward offset of its radius or more refused in words, no crash.
target_sources(test_geometry_base PRIVATE tests/test_profile_offset_small_circle.cpp)
add_test(NAME geometry.profile_offset_small_circle COMMAND test_geometry_base profile_offset_small_circle)
set_tests_properties(geometry.profile_offset_small_circle PROPERTIES TIMEOUT 60)
