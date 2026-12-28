# SPDX-License-Identifier: MIT
# The threads of copies that patterns built with other values or in another
# size, on the real kernel (mitcad#6736; copied-threads-test.py): a tapped
# hole's copies with the length and offset their row or step set, as their
# callouts write them; a Thread feature on every copy of a Table Pattern of
# its hole and of its body; an Rc thread in a hole and in a body patterned at
# 50 % along its own cone, whole and partial.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.copied_threads
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/copied-threads-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/copied-threads")
  set_tests_properties(cli.copied_threads PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
