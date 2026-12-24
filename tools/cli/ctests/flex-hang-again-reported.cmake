# SPDX-License-Identifier: MIT
# A long cable let hang again from its route (mitcad#1952, the Let It Hang
# panel's Drop Again) on the reported design of a hanging cable, found by
# its content id in flex-hang-lock/ under MITCAD_MITCAD_REPORTED, with the
# real kernel (flex-hang-again-reported-test.py): a chain of about 400
# points let hang from its first end falls, is pulled and let go, and with
# `restart` is exactly where it was let hang from, its pins and length kept,
# and falls the same way again (skipped without the design).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.flex_hang_again_reported
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/flex-hang-again-reported-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/flex-hang-again-reported")
  set_tests_properties(cli.flex_hang_again_reported PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1"
    SKIP_REGULAR_EXPRESSION "flex hang again reported: skipped")
endif()
