# SPDX-License-Identifier: MIT
# Profile offsets for a solid Extrude or Revolve (mitcad#3211): a plate with
# a hole offset outward and inward, a hole the offset closes, a tilted
# frame, and the offsets refused in words (nothing left, a split, no
# number).
target_sources(test_geometry_base PRIVATE tests/test_profile_offset.cpp)
add_test(NAME geometry.profile_offset COMMAND test_geometry_base profile_offset)
set_tests_properties(geometry.profile_offset PROPERTIES TIMEOUT 60)
