# SPDX-License-Identifier: MIT
# A closed-wound spring made here joined with its loops by the real kernel
# (mitcad#8169, W-646; closed-spring-join-test.py): both loops swept onto the
# coil by Join with wire of 4.5 and 4.499 mm at a pitch of 4.5 mm, and loop,
# bend, helix, bend and loop united by one Combine: one valid body, its volume,
# undo, redo, reopened; a tool that does not touch stays apart, said in words.
find_package(Python3 COMPONENTS Interpreter QUIET)
if(Python3_Interpreter_FOUND)
  add_test(NAME cli.closed_spring_join
    COMMAND "${Python3_EXECUTABLE}" "${CMAKE_CURRENT_SOURCE_DIR}/closed-spring-join-test.py"
            --cli "$<TARGET_FILE:mitcad-cli>"
            --work "${CMAKE_CURRENT_BINARY_DIR}/closed-spring-join")
  set_tests_properties(cli.closed_spring_join PROPERTIES TIMEOUT 300
    ENVIRONMENT "PYTHONDONTWRITEBYTECODE=1")
endif()
