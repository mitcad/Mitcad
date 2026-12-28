# SPDX-License-Identifier: MIT
# Lofts from a polygon to a circle shelled with both ends open and offset
# closed, with the port's patches 1130 and 1190 (mitcad#1184, mitcad#1193).
# One ctest per loft (mitcad#1565).
target_sources(test_geometry_loft_shell PRIVATE tests/test_shell_loft_to_circle.cpp)
foreach(part IN ITEMS octagon_24_5_seam_0 lean_in_8 facade)
  add_test(NAME geometry.shell_loft_to_circle.${part} COMMAND test_geometry_loft_shell shell_loft_to_circle ${part})
  set_tests_properties(geometry.shell_loft_to_circle.${part} PROPERTIES TIMEOUT 300)
endforeach()
