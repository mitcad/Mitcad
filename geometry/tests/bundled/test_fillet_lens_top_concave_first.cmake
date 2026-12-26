# SPDX-License-Identifier: MIT
# Both edges of a lens-shaped top narrower than their rounding, concave and
# convex, in one fillet (mitcad#3375): the concave edge first, then the
# convex one along the side; also at one fin and at two far apart whose
# feet are rounded too, as a pattern's copies are. (The dressup's tries
# traced, so that a failure shows which pass did not build.)
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_lens_top_concave_first.cpp)
target_link_libraries(test_geometry_fillet_f_n PRIVATE mitcad_geometry_analysis)
add_test(NAME geometry.fillet_lens_top_concave_first COMMAND test_geometry_fillet_f_n fillet_lens_top_concave_first)
set_tests_properties(geometry.fillet_lens_top_concave_first PROPERTIES TIMEOUT 300
  ENVIRONMENT "MITCAD_DRESSUP_TRACE=1;MITCAD_DRESSUP_TRIES=starts")
