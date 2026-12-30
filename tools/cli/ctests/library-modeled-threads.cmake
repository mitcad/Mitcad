# SPDX-License-Identifier: MIT
# Modeled Threads of library components (mitcad#6716): a threaded rod and a
# nut of a library made in the test, linked with their threads as thread
# data and modeled; the linked bodies' threads, the volumes, the
# interference check of the pair both ways, one line of the parts list, the
# choice kept over a size and in the file; the threads that stay cosmetic
# told by the preview and the insert, the preview's volume the placed body's
# (mitcad#7715) (library-modeled-threads-test.py); needs git.
find_package(Git QUIET)
find_package(Python3 COMPONENTS Interpreter QUIET)
if(GIT_FOUND AND Python3_Interpreter_FOUND)
  add_test(NAME cli.library_modeled_threads
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/library-modeled-threads-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --git "${GIT_EXECUTABLE}"
            --work "${CMAKE_CURRENT_BINARY_DIR}/library-modeled-threads")
  set_tests_properties(cli.library_modeled_threads PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
