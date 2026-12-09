# SPDX-License-Identifier: MIT
# Split for Print Bed By Plane (mitcad#3779): a block that fits the bed cut
# at an oblique plane, a pin at each point along the plane's normal, a point
# too near the block's side left out and marked, a point moved; dovetails
# with Flip, the tenons grown from the other piece. One ctest per part.
target_sources(test_core_bridge PRIVATE tests/test_plane_print_split.cpp)
foreach(part IN ITEMS pins dovetail)
  add_test(NAME core.plane_print_split.${part} COMMAND test_core_bridge plane_print_split ${part})
  set_tests_properties(core.plane_print_split.${part} PROPERTIES TIMEOUT 300)
endforeach()
