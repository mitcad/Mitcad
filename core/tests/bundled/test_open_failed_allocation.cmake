# SPDX-License-Identifier: MIT
# The open of a design of 390 features, fillets after one another among
# them, while an allocation in the geometry kernel fails with ample memory
# (mitcad#8181): in work beside it and in a fillet of its own the open is
# refused in words that say so, in the join of faces on one surface it goes
# on (W-1034). The files go to the build directory.
target_sources(test_core_bridge PRIVATE tests/test_open_failed_allocation.cpp)
add_test(NAME core.open_failed_allocation
         COMMAND test_core_bridge open_failed_allocation "${CMAKE_CURRENT_BINARY_DIR}/open-failed-allocation")
set_tests_properties(core.open_failed_allocation PROPERTIES TIMEOUT 120)
# The same on the reported design of MitCad Cloud report 2863, found by its
# content id (tests/open-failed-allocation-reported-test.cmake); skipped
# without `cloud-2863/` under MITCAD_MITCAD_REPORTED.
add_test(NAME core.open_failed_allocation_reported
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/open-failed-allocation-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/open-failed-allocation-reported-test.cmake")
set_tests_properties(core.open_failed_allocation_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "open failed allocation reported: skipped" TIMEOUT 300)
