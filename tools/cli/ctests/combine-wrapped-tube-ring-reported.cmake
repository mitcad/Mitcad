# SPDX-License-Identifier: MIT
# Combine on neighbouring copies of a wrapped tube segment round a ring
# (mitcad#6829, mitcad#7122, mitcad#7213, mitcad#7344, MitCad Cloud report
# 2478), the design found by its content id in cloud-2478/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (combine-wrapped-tube-ring-reported.py): the segment joined with its
# neighbour on each side, previewed and accepted, into one valid solid that
# holds both; `.flat`, the segment before it is bent and a moved copy of it
# joined, intersected and cut, in both orders, into valid solids of the exact
# volumes; `.bent-Body18` and `.bent-Body92`, the design's own bent neighbours
# intersected and cut in both orders, into valid solids that hold one copy
# together (all skipped without the design). `.store` opens the design as it
# is and fills the result store the others open it with; evaluating it takes
# about 180 s, so these run twice a day (tools/test-categories.tsv). The
# faults themselves are in every check, on small bodies: geometry.port.7122
# and geometry.port.7213.
# `.ring`, all 76 copies in one Combine, runs on request only (extra-slow):
# it took over 40 minutes and 14 GB where the pairs did not join.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  foreach(part store Body8-Body18 Body8-Body92 flat bent-Body18 bent-Body92 ring)
    set(test cli.combine_wrapped_tube_ring_reported.${part})
    add_test(NAME ${test}
      COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/combine-wrapped-tube-ring-reported.py"
              --cli "$<TARGET_FILE:mitcad-cli>"
              --work "${CMAKE_CURRENT_BINARY_DIR}/combine-wrapped-tube-ring-reported"
              --part ${part})
    set_tests_properties(${test} PROPERTIES TIMEOUT 2400
      ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
      SKIP_REGULAR_EXPRESSION "combine wrapped tube ring reported: skipped")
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
