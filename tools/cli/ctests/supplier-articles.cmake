# SPDX-License-Identifier: MIT
# McMaster-Carr's articles (mitcad#6180, tools/libraries/mcmaster_articles.py)
# against the rows of the fastener generator: standard, size, length and
# thread, the counts and some numbers (supplier-articles-test.py). Needs only
# Python.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.supplier-articles
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/supplier-articles-test.py"
            --libraries "${PROJECT_SOURCE_DIR}/tools/libraries")
  set_tests_properties(cli.supplier-articles PROPERTIES TIMEOUT 100
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
