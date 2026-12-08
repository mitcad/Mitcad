# SPDX-License-Identifier: MIT
# Unfold and Refold of the curved panel in the reported design of MitCad
# Cloud report #1127 (mitcad#3613, after mitcad#3393), with the real kernel,
# found by its content id under MITCAD_MITCAD_REPORTED in cloud-1127/
# (skipped without it): the converted cylindrical panel laid flat by an
# Unfold with the panel as its Fixed Face and no bends, four circles evenly
# spaced on a square grid cut through the blank and a Hole at its middle,
# folded back by
# Refold with the openings at their developed places round the cylinder;
# undone and redone, the pattern edited earlier, saved and reopened
# (sheet-unfold-curved-reported-test.cmake).
add_test(NAME cli.sheet_unfold_curved_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/sheet-unfold-curved-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/sheet-unfold-curved-reported-test.cmake")
set_tests_properties(cli.sheet_unfold_curved_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "sheet unfold curved reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.sheet_unfold_curved_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
