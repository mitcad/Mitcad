# SPDX-License-Identifier: MIT
# Thread features on the copies a Size per Step makes, on the real kernel
# (mitcad#6741; scaled-thread-features-test.py): a cosmetic Rc 3/4 at 50 %
# has the Rc 1/4's cone, a modelled M10 at 80 % is an M8, a copy no size is
# small enough for has no thread and a warning, and copies at 100 % are the
# original's.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.scaled_thread_features
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/scaled-thread-features-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/scaled-thread-features")
  set_tests_properties(cli.scaled_thread_features PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
