# SPDX-License-Identifier: MIT
# A pin placed directly in a clevis' hole, on the hole's own mount frame, in
# the size of the hole (mitcad#6398, pin-in-clevis-hole-test.py): the axes
# meet, no volume is shared, also after the clevis is moved and made one
# size larger; a pin too large shares the ring it should.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.pin_in_clevis_hole
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/pin-in-clevis-hole-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/pin-in-clevis-hole")
  set_tests_properties(cli.pin_in_clevis_hole PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
