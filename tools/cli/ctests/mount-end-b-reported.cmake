# SPDX-License-Identifier: MIT
# Mount Component from End B with Count on the reporter's design of MitCad
# Cloud report #2609 (mitcad#7306), found by its content id in cloud-2609/
# under MITCAD_MITCAD_REPORTED, with the real kernel
# (mount-end-b-reported-test.py): the reported mount goes on the fifth tube
# as on the four others, its nine copies along the tube, every hole through
# its first wall (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.mount_end_b_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/mount-end-b-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/mount-end-b-reported")
  set_tests_properties(cli.mount_end_b_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "mount end b reported: skipped")
endif()
