# SPDX-License-Identifier: MIT
# Fillet's Full Round along a helix (mitcad#8050): the crest of a bar swept
# three quarters of a turn and six turns, taken away by two roundings that only
# touch, at the exact radius, and a constant fillet with that radius; and the
# reported thread's, round a core with its roots rounded.
target_sources(test_geometry_fillet_f_n PRIVATE tests/test_fillet_full_round_helix.cpp)
add_test(NAME geometry.fillet_full_round_helix COMMAND test_geometry_fillet_f_n fillet_full_round_helix)
set_tests_properties(geometry.fillet_full_round_helix PROPERTIES TIMEOUT 600
  ENVIRONMENT "MITCAD_DRESSUP_TRACE=contours;MITCAD_DRESSUP_TRIES=1;MITCAD_TRACE_FILLET_WALK=1")
