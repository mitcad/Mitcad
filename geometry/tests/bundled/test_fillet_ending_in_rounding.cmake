# SPDX-License-Identifier: MIT
# A rounding of an edge that ends in an earlier rounding taking its place
# (mitcad#6050, MitCad Cloud report #2276): a slot's ceiling beside a wall,
# the slot's end rounded before. The rounding rolls on past the edge's end
# on the wall and the ceiling's bend until the earlier rounding is as wide
# as it is, on one side and on both.
target_sources(test_geometry_fillet_a_e PRIVATE tests/test_fillet_ending_in_rounding.cpp)
add_test(NAME geometry.fillet_ending_in_rounding COMMAND test_geometry_fillet_a_e fillet_ending_in_rounding)
# (Traced, which changes no result: a refusal says which step gave way.)
set_tests_properties(geometry.fillet_ending_in_rounding PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_DRESSUP_TRACE=1")
