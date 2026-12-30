# SPDX-License-Identifier: MIT
# The components of a joint whose face goes from a linked design file stay
# where they were (mitcad#7945, link-lost-face-test.py): a stand linked as it
# is and with options loses its boss, taken by Update All Links and by opening
# the design; the peg on the boss, a ring grouped with it and a cap joined to
# it.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.link_lost_face
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/link-lost-face-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/link-lost-face")
  set_tests_properties(cli.link_lost_face PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
