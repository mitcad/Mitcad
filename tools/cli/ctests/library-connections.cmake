# SPDX-License-Identifier: MIT
# The parts library's connections (mitcad#7472, library-connections-test.py):
# make-profile-library.py's own check of its group files: each connection
# has a source and fits a profile, its parts and screws are in the library,
# and a misspelled field or a missing source is refused; needs only Python.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.library_connections
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/library-connections-test.py"
            --libraries "${PROJECT_SOURCE_DIR}/tools/libraries")
  set_tests_properties(cli.library_connections PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
