# SPDX-License-Identifier: MIT
# A design with a join tolerance, as an import makes one, inserted as a copy
# into an exact design (mitcad#7119; copy-join-tolerance-test.py): the joins
# of the copy work as in its design and the design's own stay exact, from a
# file, with chosen parts and from a library made in the test, also opened
# again; and an exact design in one with a tolerance. Needs git.
find_package(Git QUIET)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(GIT_FOUND AND Python3_Interpreter_FOUND)
  add_test(NAME cli.copy_join_tolerance
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/copy-join-tolerance-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --git "${GIT_EXECUTABLE}"
            --work "${CMAKE_CURRENT_BINARY_DIR}/copy-join-tolerance")
  set_tests_properties(cli.copy_join_tolerance PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
