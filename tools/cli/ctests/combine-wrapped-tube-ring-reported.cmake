# SPDX-License-Identifier: MIT
# Combine on neighbouring copies of a wrapped tube segment round a ring
# (mitcad#6829, mitcad#7122, mitcad#7213, mitcad#7344, MitCad Cloud report
# 2478), the design found by its content id in cloud-2478/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (combine-wrapped-tube-ring-reported.py): the segment joined with its
# neighbour on each side, previewed and accepted, into one valid solid that
# holds both; `.flat-<operation>`, the segment before it is bent and a moved
# copy of it joined, intersected or cut into valid solids of the exact
# volumes; `.bent-Body18-<operation>` and `.bent-Body92-<operation>`, the
# design's own bent neighbours intersected or cut into valid solids, the
# overlap and one copy without it (all skipped without the design). Each
# operation is a test, and with the target and the tool changed over
# (`-reversed`) another: together they were the longest tests of a round.
# `.store` opens the design as it is and fills the result store the others
# open it with; evaluating it takes about 180 s, so these run twice a day
# (tools/test-categories.tsv). The faults themselves are in every check, on
# small bodies: geometry.port.7122 and geometry.port.7213.
# `.ring`, all 76 copies in one Combine, runs on request only (extra-slow):
# one union of 13224 faces, some 15 minutes and 7.5 GB in OCCT alone.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  set(wrapped_tube_ring_parts store Body8-Body18 Body8-Body92 ring)
  foreach(order "" -reversed)
    foreach(operation join intersect cut)
      list(APPEND wrapped_tube_ring_parts flat-${operation}${order})
    endforeach()
    foreach(operation intersect cut)
      list(APPEND wrapped_tube_ring_parts bent-Body18-${operation}${order} bent-Body92-${operation}${order})
    endforeach()
  endforeach()
  foreach(part IN LISTS wrapped_tube_ring_parts)
    set(test cli.combine_wrapped_tube_ring_reported.${part})
    add_test(NAME ${test}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/combine-wrapped-tube-ring-reported.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/combine-wrapped-tube-ring-reported"
              --part ${part})
    set_tests_properties(${test} PROPERTIES TIMEOUT 2400
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "combine wrapped tube ring reported: skipped")
    # What the test runner books on a machine without a history: the busy
    # cores (the median) and the peak (the largest) of five runs each on the
    # cluster, 29. and 30.12.2026. Those of flat-* and bent-* were measured
    # on the tests they are split from, which ran the same operations one
    # after the other. The ring has no run that passed.
    if(part STREQUAL "store")
      set_tests_properties(${test} PROPERTIES PROCESSORS 5)  # 4.6; 2.62 GiB
      set_property(TEST ${test} APPEND PROPERTY ENVIRONMENT "MITCAD_TEST_PEAK=2700M")
    elseif(part MATCHES "^Body8-")
      set_tests_properties(${test} PROPERTIES PROCESSORS 14)  # 14.4; 2.28 GiB
      set_property(TEST ${test} APPEND PROPERTY ENVIRONMENT "MITCAD_TEST_PEAK=2400M")
    elseif(part MATCHES "^flat-")
      set_tests_properties(${test} PROPERTIES PROCESSORS 14)  # 14.0; 2.61 GiB
      set_property(TEST ${test} APPEND PROPERTY ENVIRONMENT "MITCAD_TEST_PEAK=2700M")
    elseif(part MATCHES "^bent-")
      set_tests_properties(${test} PROPERTIES PROCESSORS 12)  # 12.1 and 11.9; 2.88 GiB
      set_property(TEST ${test} APPEND PROPERTY ENVIRONMENT "MITCAD_TEST_PEAK=3000M")
    endif()
    if(part STREQUAL "store")
      set_tests_properties(${test} PROPERTIES FIXTURES_SETUP cli_combine_wrapped_tube_ring_store)
    else()
      set_tests_properties(${test} PROPERTIES FIXTURES_REQUIRED cli_combine_wrapped_tube_ring_store)
    endif()
    if(part STREQUAL "ring")
      set_tests_properties(${test} PROPERTIES LABELS extra-slow)
    endif()
    if(WIN32)
      set_property(TEST ${test} APPEND PROPERTY ENVIRONMENT_MODIFICATION
        "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
    endif()
  endforeach()
endif()
