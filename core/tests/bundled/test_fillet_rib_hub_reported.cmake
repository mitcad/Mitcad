# SPDX-License-Identifier: MIT
# The 2 mm rounding where a rib's top meets the cylindrical hub, on either
# side of the XZ plane, on the reported design of MitCad Cloud report 2191
# (mitcad#5706): the design as saved (Fillet8 on one junction), the
# junction across the plane added after it (previewed and committed), and
# the other order (Fillet8 edited to the junction across the plane, the
# saved pick's added after it): each built, Body1 valid and closed, the
# junctions rounded away, preview and commit agreeing, both orders the same
# material, kept on reopening, and the rounded sides alike under the
# reflection about the XZ plane where Body1 before Fillet8 is. The design is
# found by its content id (tests/fillet-rib-hub-reported-test.cmake);
# skipped without `cloud-2191/` under MITCAD_MITCAD_REPORTED.
target_sources(test_core_bridge PRIVATE tests/test_fillet_rib_hub_reported.cpp)
add_test(NAME core.fillet_rib_hub_reported
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/fillet-rib-hub-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet-rib-hub-reported-test.cmake")
set_tests_properties(core.fillet_rib_hub_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "fillet rib hub reported: skipped" TIMEOUT 1200)
