# SPDX-License-Identifier: MIT
# A Combine cut's clearance (mitcad#2928): a 10 mm pin cut with a 0.15 mm
# clearance leaves a 10.3 mm cavity and stays 10 mm, the clearance edited,
# saved and opened again; a zero clearance and none cut as before; two
# pins each grown where they are. One ctest per part.
target_sources(test_core_bridge PRIVATE tests/test_combine_clearance.cpp)
foreach(part IN ITEMS pin zero two_tools)
  add_test(NAME core.combine_clearance.${part} COMMAND test_core_bridge combine_clearance ${part})
  set_tests_properties(core.combine_clearance.${part} PROPERTIES TIMEOUT 300)
endforeach()
