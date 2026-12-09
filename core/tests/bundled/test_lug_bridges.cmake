# SPDX-License-Identifier: MIT
# Two lugs bridged on the reported design of GitHub #1321 (mitcad#3822):
# Surface Loft through the facing edges along the design's two blend curves
# as rails (one valid face, the rails' corners paired, no twist; a section
# the rails miss refused naming both), and Blend Surface from one lug's
# edge to the other's (one valid face through the four corners; Reverse
# Edge Pairing pairs them the other way). One ctest per part; skipped
# without `github-1321/` under MITCAD_MITCAD_REPORTED.
target_sources(test_core_bridge PRIVATE tests/test_lug_bridges.cpp)
foreach(part IN ITEMS loft blend)
  add_test(NAME core.lug_bridges.${part}
    COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
            "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/lug-bridges-reported-${part}" "-DPART=${part}"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/lug-bridges-reported-test.cmake")
  set_tests_properties(core.lug_bridges.${part} PROPERTIES
    SKIP_REGULAR_EXPRESSION "lug bridges reported: skipped" TIMEOUT 600)
endforeach()
