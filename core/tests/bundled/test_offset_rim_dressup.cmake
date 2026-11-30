# SPDX-License-Identifier: MIT
# Chamfer and Fillet on the rim of a wall made from a spline and its sketch
# offset, whose side face is creased where the offset's folds were cut away
# (mitcad#2736): chamfers of 0.5 and 0.1 mm, 0.5 mm with Tangent Chain off,
# a 0.5 mm fillet, and the 0.5 mm chamfer of the rim along the spline itself.
# One ctest per part.
target_sources(test_core_bridge PRIVATE tests/test_offset_rim_dressup.cpp)
foreach(part IN ITEMS chamfer_05 chamfer_01 chamfer_off fillet source)
  add_test(NAME core.offset_rim_dressup.${part} COMMAND test_core_bridge offset_rim_dressup ${part})
  set_tests_properties(core.offset_rim_dressup.${part} PROPERTIES TIMEOUT 300)
endforeach()
