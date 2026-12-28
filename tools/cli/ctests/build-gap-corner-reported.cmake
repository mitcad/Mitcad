# SPDX-License-Identifier: MIT
# Middle of Gap beside a corner (mitcad#7303) on the reported design of
# MitCad Cloud report #2605, found in cloud-2605/ under
# MITCAD_MITCAD_REPORTED, with the real kernel
# (build-gap-corner-reported-test.py): the two middle of gap markers on a
# rail that hangs from a corner member, the crossbars placed at them, the
# width changed, undone, saved and opened again, and the crossbar the older
# version left 25.4 mm off centred by Offset 0 (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.build_gap_corner_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/build-gap-corner-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/build-gap-corner-reported")
  set_tests_properties(cli.build_gap_corner_reported PROPERTIES TIMEOUT 600
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "build gap corner reported: skipped")
  if(WIN32)
    set_property(TEST cli.build_gap_corner_reported APPEND PROPERTY ENVIRONMENT_MODIFICATION
      "PATH=path_list_prepend:$<TARGET_FILE_DIR:Qt6::Core>")
  endif()
endif()
