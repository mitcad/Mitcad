# SPDX-License-Identifier: MIT
# Combine Join on sections of a wrapped ring (mitcad#5744, MitCad Cloud
# report 2223), the design found by its content id in cloud-2223/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (combine-wrapped-ring-sections-reported-test.py): the pattern's copies and
# the four saved sections valid, neighbours touching, the others apart; each
# pair of neighbouring sections joined in both orders into one valid solid
# holding both, the same after a recompute and reopening (the shared
# union's trace and its shapes kept where one fails); the pairs that lie
# apart kept apart (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.combine_wrapped_ring_sections_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/combine-wrapped-ring-sections-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/combine-wrapped-ring-sections-reported")
  set_tests_properties(cli.combine_wrapped_ring_sections_reported PROPERTIES TIMEOUT 3600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "combine wrapped ring sections reported: skipped")
  if(WIN32)
    set_property(TEST cli.combine_wrapped_ring_sections_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
