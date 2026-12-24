# SPDX-License-Identifier: MIT
# Where End A and End B are for Mount Component's From, on the reporter's
# design of MitCad Cloud report #2385 (mitcad#6293), found by its content id
# in cloud-2385/ under MITCAD_MITCAD_REPORTED, with the real kernel
# (mount-from-ends-reported-test.py): the reported mount previewed from End B
# and from End A gives the tube's two ends, the component at the one named
# (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.mount_from_ends_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/mount-from-ends-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/mount-from-ends-reported")
  set_tests_properties(cli.mount_from_ends_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "mount from ends reported: skipped")
endif()
