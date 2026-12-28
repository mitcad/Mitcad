# SPDX-License-Identifier: MIT
# No result is taken or refused by whether two volumes or areas agree closely
# where the geometry kernel's rule of one set of points over a whole edge
# measured them (mitcad#7186); the reading of the sources and its own check on
# planted ones.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME geometry.tight-measures
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tests/tight-measures-test.py"
            "${CMAKE_CURRENT_SOURCE_DIR}/src")
  add_test(NAME geometry.tight-measures-self-test
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/tests/tight-measures-test.py" --self-test)
endif()
