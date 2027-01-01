# SPDX-License-Identifier: MIT
# A library sent by library_submit with "make_views" (mitcad#8141): the 3D
# view in the default size with only what the design shows, the size table, a
# component without a view, and nothing uploaded again, against the stand-in
# service (library-views-test.py).
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.library_views
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/library-views-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>" --work "${CMAKE_CURRENT_BINARY_DIR}/library-views")
  set_tests_properties(cli.library_views PROPERTIES TIMEOUT 120
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
