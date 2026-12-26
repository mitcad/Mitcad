# SPDX-License-Identifier: MIT
# A shaft's end bevelled deeper than the flat in it, with the port's patch
# 6219 (mitcad#6219), through MitCad's chamfer. With the traces of the
# chamfer's tries and of the join of faces on one surface, so that a
# failure's log shows which way built it.
target_sources(test_geometry_chamfer PRIVATE tests/test_chamfer_rim_over_flat.cpp)
add_test(NAME geometry.chamfer_rim_over_flat COMMAND test_geometry_chamfer chamfer_rim_over_flat)
set_tests_properties(geometry.chamfer_rim_over_flat PROPERTIES TIMEOUT 100
  ENVIRONMENT "MITCAD_DRESSUP_TRACE=1;MITCAD_DRESSUP_TRIES=1;MITCAD_IMPORT_TRACE=1")
