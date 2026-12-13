# SPDX-License-Identifier: MIT
# MitCad Cloud report #1794's design (mitcad#4563), the archive under
# MITCAD_MITCAD_REPORTED in cloud-1794/: the rims of a slotted cylinder
# chamfered with 1.5 round the slot's roundings of 1 are refused, naming
# 1 mm as the most that fits, and build one closed solid without a warning
# at 1 and 0.8 (chamfer-crossing-reported-test.cmake; skipped without the
# design; the synthetic case is geometry.chamfer_wider_than_rounded_corner).
add_test(NAME cli.chamfer_crossing_reported
  COMMAND "${CMAKE_COMMAND}" "-DCLI=$<TARGET_FILE:mitcad-cli>"
          "-DSCRIPTS=${CMAKE_CURRENT_SOURCE_DIR}/tests"
          "-DWORK=${CMAKE_CURRENT_BINARY_DIR}/chamfer-crossing-reported"
          -P "${CMAKE_CURRENT_SOURCE_DIR}/chamfer-crossing-reported-test.cmake")
set_tests_properties(cli.chamfer_crossing_reported PROPERTIES
  SKIP_REGULAR_EXPRESSION "chamfer crossing reported: skipped" TIMEOUT 600)
if(WIN32)
  set_property(TEST cli.chamfer_crossing_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
    "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
endif()
