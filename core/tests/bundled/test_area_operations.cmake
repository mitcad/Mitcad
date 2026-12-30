# SPDX-License-Identifier: MIT
# New Bodies of Extrude and Revolve with the real kernel (mitcad#7513): two
# rectangles that touch are two valid solids that share no face or edge, of
# exact volumes: straight, with a taper, up to a slanting plane, turned
# fully and by 90 degrees. One ctest per command.
target_sources(test_core_bridge PRIVATE tests/test_area_operations.cpp)
foreach(part IN ITEMS extrude revolve)
  add_test(NAME core.area_operations.${part} COMMAND test_core_bridge area_operations ${part})
  set_tests_properties(core.area_operations.${part} PROPERTIES TIMEOUT 120)
endforeach()
