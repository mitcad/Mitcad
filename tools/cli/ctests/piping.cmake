# SPDX-License-Identifier: MIT
# Pipe lines from library components (mitcad#7161, piping-test.py), with the
# test library of tools/ui-scripts/piping: a line in each joint against
# lengths worked out by hand, a flange set with its bolts in line with the
# holes and a weld seam, the seam of a flange with play round its pipe
# (mitcad#7429), a pipe to a face and to an end that move, an edit,
# the lists. Needs git (the library is made and fetched in the test's
# folder).
find_package(Git QUIET)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(GIT_FOUND AND Python3_Interpreter_FOUND)
  add_test(NAME cli.piping
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/piping-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --git "${GIT_EXECUTABLE}"
            --work "${CMAKE_CURRENT_BINARY_DIR}/piping")
  set_tests_properties(cli.piping PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
