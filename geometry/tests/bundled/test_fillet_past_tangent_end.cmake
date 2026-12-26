# SPDX-License-Identifier: MIT
# A rounding that ends where the face beside it runs tangentially into
# another (mitcad#6518, GitHub #1886): a leg's inner edge under a tube, the leg
# joined to the tube's end by a rounding of 10. The rounding rolls on over
# that rounding's cylinder continued, and the end's plane cuts it off.
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_past_tangent_end.cpp)
add_test(NAME geometry.fillet_past_tangent_end COMMAND test_geometry_fillet_o_s fillet_past_tangent_end)
# (Traced, which changes no result: a refusal says which step gave way.)
set_tests_properties(geometry.fillet_past_tangent_end PROPERTIES TIMEOUT 100
  ENVIRONMENT "MITCAD_DRESSUP_TRACE=1")
