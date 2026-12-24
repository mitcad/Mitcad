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
# Each order is a ctest of its own, run beside the other (mitcad#5994: both
# in one took 167 s and more in a bundle check), each in a folder of its
# own; the two orders' volumes are compared by a third that needs both.
# core.fillet_rib_hub_reported evaluates the design once and hands its
# results before Fillet8 over to them (each opened it twice, some 20 s of
# evaluation each time, 47 to 77 s under a check's load). The rounding added
# second takes most of what is left, some 40 s of processor time a build
# across the plane first and 64 s the saved pick's first, once for its
# preview and once as the design is opened again: an order writes its design,
# and <order>_reopened opens it. The saved pick's first and the comparison,
# which needs both, run twice a day (tools/test-categories.tsv).
target_sources(test_core_bridge PRIVATE tests/test_fillet_rib_hub_reported.cpp)
set(mitcad_fillet_rib_hub "${CMAKE_CURRENT_BINARY_DIR}/fillet-rib-hub-reported")
add_test(NAME core.fillet_rib_hub_reported
  COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
          "-DWORK=${mitcad_fillet_rib_hub}/opened" -DHAND_OVER=ON
          "-DRESULTS=${mitcad_fillet_rib_hub}/results"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet-rib-hub-reported-test.cmake")
set_tests_properties(core.fillet_rib_hub_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "fillet rib hub reported: skipped" TIMEOUT 1200
  FIXTURES_SETUP core_fillet_rib_hub_results)
foreach(order IN ITEMS saved-first across-first)
  string(REPLACE "-" "_" mitcad_fillet_rib_hub_part "${order}")
  add_test(NAME core.fillet_rib_hub_reported.${mitcad_fillet_rib_hub_part}
    COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
            "-DWORK=${mitcad_fillet_rib_hub}/${order}" "-DORDER=${order}"
            "-DVOLUME=${mitcad_fillet_rib_hub}/${order}.volume"
            "-DWRITTEN=${mitcad_fillet_rib_hub}/${order}.written.mitcad"
            "-DRESULTS=${mitcad_fillet_rib_hub}/results"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet-rib-hub-reported-test.cmake")
  set_tests_properties(core.fillet_rib_hub_reported.${mitcad_fillet_rib_hub_part} PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet rib hub reported: skipped" TIMEOUT 1200
    FIXTURES_REQUIRED core_fillet_rib_hub_results
    FIXTURES_SETUP "core_fillet_rib_hub_orders;core_fillet_rib_hub_${mitcad_fillet_rib_hub_part}")
  add_test(NAME core.fillet_rib_hub_reported.${mitcad_fillet_rib_hub_part}_reopened
    COMMAND "${CMAKE_COMMAND}" "-DTEST=$<TARGET_FILE:test_core_bridge>"
            "-DWORK=${mitcad_fillet_rib_hub}/${order}-reopened" -DREOPENED=ON
            "-DVOLUME=${mitcad_fillet_rib_hub}/${order}.volume"
            "-DWRITTEN=${mitcad_fillet_rib_hub}/${order}.written.mitcad"
            "-DRESULTS=${mitcad_fillet_rib_hub}/results"
            -P "${CMAKE_CURRENT_SOURCE_DIR}/tests/fillet-rib-hub-reported-test.cmake")
  set_tests_properties(core.fillet_rib_hub_reported.${mitcad_fillet_rib_hub_part}_reopened PROPERTIES
    SKIP_REGULAR_EXPRESSION "fillet rib hub reported: skipped" TIMEOUT 1200
    FIXTURES_REQUIRED "core_fillet_rib_hub_results;core_fillet_rib_hub_${mitcad_fillet_rib_hub_part}")
endforeach()
add_test(NAME core.fillet_rib_hub_reported.orders
  COMMAND test_core_bridge fillet_rib_hub_orders "${mitcad_fillet_rib_hub}/saved-first.volume"
          "${mitcad_fillet_rib_hub}/across-first.volume")
set_tests_properties(core.fillet_rib_hub_reported.orders PROPERTIES
  SKIP_REGULAR_EXPRESSION "fillet rib hub reported: skipped" TIMEOUT 60
  FIXTURES_REQUIRED core_fillet_rib_hub_orders)
