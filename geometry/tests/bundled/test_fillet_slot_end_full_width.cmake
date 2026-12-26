# SPDX-License-Identifier: MIT
# A slot's end rounded over its whole width from both corners, at the exact
# size as one round face: in a block and in a shaft's flat notches
# (mitcad#6209). With the traces of the fillet's tries and of the join of
# faces on one surface, so that a failure's log shows which way built it.
target_sources(test_geometry_fillet_o_s PRIVATE tests/test_fillet_slot_end_full_width.cpp)
add_test(NAME geometry.fillet_slot_end_full_width COMMAND test_geometry_fillet_o_s fillet_slot_end_full_width)
set_tests_properties(geometry.fillet_slot_end_full_width PROPERTIES TIMEOUT 100
  ENVIRONMENT "MITCAD_DRESSUP_TRIES=1;MITCAD_IMPORT_TRACE=1")
