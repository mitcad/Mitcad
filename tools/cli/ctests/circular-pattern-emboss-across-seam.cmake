# SPDX-License-Identifier: MIT
# A Circular Pattern of an emboss and its rounding on a revolved vase, one
# copy across the vase side's seam (GitHub mitcad/Mitcad#1264, mitcad#3678),
# the reported design's feature sequence with the real kernel: Adjust,
# Identical and Optimized build in preview and on OK, one body of the same
# vase's volume with its seam away from the copies; no boolean of the
# copies fails (circular-pattern-emboss-seam-test.cmake,
# tests/circular_pattern_emboss_across_seam.json).
add_test(NAME cli.circular_pattern_emboss_across_seam
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/circular-pattern-emboss-seam-test.cmake")
set_tests_properties(cli.circular_pattern_emboss_across_seam PROPERTIES TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.circular_pattern_emboss_across_seam APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
