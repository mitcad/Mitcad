# SPDX-License-Identifier: MIT
# Points inside a solid by rays (mitcad#4853): analysis_points_inside answers
# as OCCT's solid classifier on a block whose two holes meet in B-spline
# edges, and on the same block turned inside out. One ctest per part.
target_sources(test_core_bridge PRIVATE tests/test_points_inside_rays.cpp)
foreach(part IN ITEMS holes)
  add_test(NAME core.points_inside_rays.${part} COMMAND test_core_bridge points_inside_rays ${part})
  set_tests_properties(core.points_inside_rays.${part} PROPERTIES TIMEOUT 300)
endforeach()
