# SPDX-License-Identifier: MIT
# Threaded joints with one modelled thread and with countersunk or chamfered
# ends in the interference check (mitcad#6703): what is excused and what
# stays, thread mismatches, two modelled threads left to their geometry,
# copied, moved and linked modelled threads, those of a body moved before,
# between and after its copies (mitcad#7036), and modelled and tapering
# threads and countersinks on copies of a linked body (mitcad#6615)
# (interference-modeled-threads-test.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.interference_modeled_threads
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/interference-modeled-threads-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/interference-modeled-threads")
  set_tests_properties(cli.interference_modeled_threads PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
