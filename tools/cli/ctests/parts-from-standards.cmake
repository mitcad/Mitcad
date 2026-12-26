# SPDX-License-Identifier: MIT
# The parts library's 201 parts drawn from standards and published
# dimensions (mitcad#6750, parts-from-standards-test.py), read from the
# group files: none names a supplier's source file, each has its standard or
# the reason it has none, and its article numbers, rows, build block and
# mount frames are those of the library's version 2.13.0
# (parts-from-standards.json); needs only Python.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.parts-from-standards
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/parts-from-standards-test.py"
            --libraries "${PROJECT_SOURCE_DIR}/tools/libraries")
  set_tests_properties(cli.parts-from-standards PROPERTIES ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
